//! The audio timeline, rendered to one WAV, and the mux that joins it.
//!
//! # 🔴 This uses the ffmpeg command line, and `TASK-0304` says `symphonia`
//!
//! The task file names `symphonia` to decode and `rubato` to resample. **This
//! module uses neither, on purpose**, and the reason is decision `D1`: our own
//! engine, `wgpu` to composite, and the ffmpeg command line to decode. Every
//! other decode in this build already goes that way.
//!
//! What ffmpeg gives here, that two new crates would have to earn back:
//!
//! - It reads every codec the user's files carry. `symphonia` reads a list.
//! - `aresample` already resamples, and `aformat` already lays out channels.
//! - The mux is ffmpeg either way, so the process is paid for already.
//! - Zero new dependencies in a crate that today has four.
//!
//! ⛔ **What this choice costs, and when to pay it back:** `symphonia` decodes
//! in process, which is what audio PLAYBACK in the window will need. `TASK-0304`
//! rules playback out — "the user hears the exported file, not the preview" — so
//! the cost is not due yet. When the transport plays sound, that is the task
//! that brings `symphonia` in.
//!
//! # Sample counts, never seconds
//!
//! A float second is how audio drift starts. Every length here is a whole number
//! of samples, and every placement is a whole number of samples. `apad` and
//! `atrim=end_sample` make the length exact even when a source ends early, so
//! the WAV holds the samples the timeline asks for and not one more.

use std::path::{Path, PathBuf};
use std::process::Command;

use vedit_core::{TICKS_PER_SECOND, Ticks};

use crate::decode::seconds_text;
use crate::probe::{ProbeError, probe};

/// The sample rate every export writes.
///
/// 48 kHz is what video carries. A project rate that followed the first imported
/// file would resample the second one, and every later mix would inherit it.
pub const EXPORT_SAMPLE_RATE: u32 = 48_000;

/// One piece of sound to place on the timeline.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AudioSpan {
    /// The file to read.
    pub source: PathBuf,
    /// The first tick to read from the source.
    pub source_in: Ticks,
    /// The tick after the last one to read from the source.
    pub source_out: Ticks,
    /// Where the piece starts on the timeline.
    pub at: Ticks,
}

impl AudioSpan {
    /// How long the piece runs.
    #[must_use]
    pub fn duration(&self) -> Ticks {
        Ticks((self.source_out.0 - self.source_in.0).max(0))
    }
}

/// What one audio render did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AudioReport {
    /// The WAV that now exists.
    pub path: PathBuf,
    /// The rate it carries.
    pub rate: u32,
    /// How many samples per channel it holds.
    pub samples: u64,
    /// How long that is.
    pub duration: Ticks,
    /// How many spans carried sound.
    pub spans: usize,
    /// How many spans were skipped because their source has none.
    pub silent_sources: usize,
}

/// Why the sound did not come out.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    /// `ffmpeg` is not on the PATH.
    #[error(
        "cannot run `ffmpeg`: {source}. The audio renders through the ffmpeg \
         command line. Install ffmpeg, put it on PATH, and check it with \
         `ffmpeg -version`"
    )]
    FfmpegMissing {
        /// What the operating system reported.
        source: std::io::Error,
    },
    /// `ffmpeg` ran and refused.
    #[error("ffmpeg cannot {doing} and exited with {code}: {message}")]
    Rejected {
        /// What it was asked to do.
        doing: String,
        /// The exit code, or `no code` when a signal stopped it.
        code: String,
        /// What ffmpeg printed on its error stream.
        message: String,
    },
    /// A source could not be read.
    #[error("the audio cannot read a source: {0}")]
    Probe(#[from] ProbeError),
    /// No span on the timeline carries sound.
    #[error("no clip on this timeline carries sound, so there is nothing to render")]
    Silent,
    /// The sound and the picture do not last the same.
    ///
    /// 🔴 **This is the `Done when` of `TASK-0304` as an error type.** A sync
    /// fault of two frames is invisible in the first second and obvious after
    /// two minutes, and no test in this repo can hear it. So the two numbers get
    /// compared before the mux, and a mismatch stops the export.
    #[error(
        "the sound runs {audio:?} and the picture runs {video:?}, which is \
         {off_by_frames} frame(s) apart and more than the one frame allowed. \
         The export stopped before the mux. Report both numbers"
    )]
    OutOfSync {
        /// How long the sound runs.
        audio: Ticks,
        /// How long the picture runs.
        video: Ticks,
        /// The gap, in frames.
        off_by_frames: f32,
    },
}

/// How many samples a stretch of time holds at a rate.
///
/// It floors, like `frame_count` in the export. A tick range that ends inside a
/// sample does not gain one.
#[must_use]
pub fn samples_for(span: Ticks, rate: u32) -> u64 {
    if span.0 <= 0 || rate == 0 {
        return 0;
    }
    let numerator = span.0 as i128 * i128::from(rate);
    u64::try_from(numerator / i128::from(TICKS_PER_SECOND)).unwrap_or(0)
}

/// How long a count of samples runs.
#[must_use]
pub fn ticks_for(samples: u64, rate: u32) -> Ticks {
    if rate == 0 {
        return Ticks::ZERO;
    }
    let numerator = i128::from(samples) * i128::from(TICKS_PER_SECOND);
    Ticks(i64::try_from(numerator / i128::from(rate)).unwrap_or(i64::MAX))
}

/// Render the audio of a timeline into one WAV of an exact length.
///
/// Spans whose source carries no sound are skipped and counted. A timeline where
/// nothing carries sound returns [`AudioError::Silent`], so a caller can write a
/// silent video instead of a broken one.
///
/// # Errors
///
/// Returns [`AudioError`] when a source cannot be probed, when no span carries
/// sound, or when `ffmpeg` is missing or refuses.
pub fn render_timeline(
    spans: &[AudioSpan],
    rate: u32,
    duration: Ticks,
    output: &Path,
) -> Result<AudioReport, AudioError> {
    let total = samples_for(duration, rate);
    if total == 0 {
        return Err(AudioError::Silent);
    }

    // Probe once per span. A source with no audio stream would break the whole
    // filter graph, and the graph names every input by number.
    let mut sounding = Vec::new();
    let mut silent = 0;
    for span in spans {
        if span.duration().0 <= 0 {
            continue;
        }
        if probe(&span.source)?.has_audio {
            sounding.push(span);
        } else {
            silent += 1;
        }
    }
    if sounding.is_empty() {
        return Err(AudioError::Silent);
    }

    let mut command = Command::new("ffmpeg");
    command
        .current_dir(crate::probe::child_working_directory())
        .args(["-v", "error", "-nostdin", "-y"]);
    for span in &sounding {
        // Seeking before `-i` is the fast path, and it is the same one the video
        // decode takes.
        command
            .args(["-ss", &seconds_text(span.source_in)])
            .arg("-i")
            .arg(crate::probe::absolute(&span.source));
    }

    let mut graph = String::new();
    for (index, span) in sounding.iter().enumerate() {
        let length = samples_for(span.duration(), rate);
        let delay = samples_for(span.at, rate);
        // `apad` then `atrim` makes the length exact even when the source runs
        // out early. Without the pad, a short source shortens the whole mix and
        // every later clip slides forward.
        graph.push_str(&format!(
            "[{index}:a]aresample={rate},aformat=sample_fmts=fltp:channel_layouts=stereo,\
             apad,atrim=end_sample={length},asetpts=PTS-STARTPTS,\
             adelay={delay}S:all=1[a{index}];"
        ));
    }
    if sounding.len() > 1 {
        for index in 0..sounding.len() {
            graph.push_str(&format!("[a{index}]"));
        }
        // `normalize=0` keeps every clip at the level it was recorded. The
        // default divides by the input count, so a two clip timeline would play
        // at half volume and nobody would know why.
        graph.push_str(&format!(
            "amix=inputs={}:normalize=0:dropout_transition=0[mixed];",
            sounding.len()
        ));
    } else {
        graph.push_str("[a0]anull[mixed];");
    }
    graph.push_str(&format!(
        "[mixed]apad,atrim=end_sample={total},asetpts=PTS-STARTPTS[out]"
    ));

    let done = command
        .args(["-filter_complex", &graph])
        .args(["-map", "[out]", "-c:a", "pcm_s16le"])
        .arg(crate::probe::absolute(output))
        .output()
        .map_err(|source| AudioError::FfmpegMissing { source })?;
    if !done.status.success() {
        return Err(AudioError::Rejected {
            doing: format!("render {} span(s) of sound", sounding.len()),
            code: done
                .status
                .code()
                .map_or_else(|| "no code".to_owned(), |c| c.to_string()),
            message: String::from_utf8_lossy(&done.stderr).trim().to_owned(),
        });
    }

    Ok(AudioReport {
        path: crate::probe::absolute(output),
        rate,
        samples: total,
        duration: ticks_for(total, rate),
        spans: sounding.len(),
        silent_sources: silent,
    })
}

/// Join a video file and a WAV into one file, and never touch the picture.
///
/// 🔴 **`-c:v copy` is not an optimisation, it is the point.** A second encode
/// of the picture would change the pixels the user already checked, and it would
/// do it after the check.
///
/// # Errors
///
/// Returns [`AudioError::OutOfSync`] when the two lengths differ by more than
/// one frame, and [`AudioError`] when `ffmpeg` is missing or refuses.
pub fn mux(
    video: &Path,
    audio: &Path,
    video_duration: Ticks,
    audio_duration: Ticks,
    fps: vedit_core::Rational,
    output: &Path,
) -> Result<(), AudioError> {
    let one_frame = Ticks::from_frame(1, fps);
    let gap = (audio_duration - video_duration).abs();
    if one_frame.0 > 0 && gap.0 > one_frame.0 {
        return Err(AudioError::OutOfSync {
            audio: audio_duration,
            video: video_duration,
            off_by_frames: gap.0 as f32 / one_frame.0 as f32,
        });
    }

    let done = Command::new("ffmpeg")
        .current_dir(crate::probe::child_working_directory())
        .args(["-v", "error", "-nostdin", "-y"])
        .arg("-i")
        .arg(crate::probe::absolute(video))
        .arg("-i")
        .arg(crate::probe::absolute(audio))
        .args(["-map", "0:v:0", "-map", "1:a:0"])
        .args(["-c:v", "copy", "-c:a", "aac", "-b:a", "192k"])
        .arg(crate::probe::absolute(output))
        .output()
        .map_err(|source| AudioError::FfmpegMissing { source })?;
    if !done.status.success() {
        return Err(AudioError::Rejected {
            doing: format!("mux {} with {}", video.display(), audio.display()),
            code: done
                .status
                .code()
                .map_or_else(|| "no code".to_owned(), |c| c.to_string()),
            message: String::from_utf8_lossy(&done.stderr).trim().to_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_second_at_48k_is_48000_samples() {
        assert_eq!(samples_for(Ticks::from_secs(1), EXPORT_SAMPLE_RATE), 48_000);
        assert_eq!(samples_for(Ticks::ZERO, EXPORT_SAMPLE_RATE), 0);
        assert_eq!(samples_for(Ticks(-90_000), EXPORT_SAMPLE_RATE), 0);
    }

    /// 🔴 The round trip that keeps the sound and the picture on one clock.
    #[test]
    fn samples_and_ticks_round_trip_without_drift() {
        for seconds in [1_i64, 7, 60, 600] {
            let span = Ticks::from_secs(seconds);
            let samples = samples_for(span, EXPORT_SAMPLE_RATE);
            assert_eq!(ticks_for(samples, EXPORT_SAMPLE_RATE), span, "{seconds} s");
        }
    }

    /// A tick count that ends inside a sample does not gain one.
    #[test]
    fn the_count_floors_and_never_rounds_up() {
        // One tick short of a second.
        let span = Ticks(TICKS_PER_SECOND - 1);
        assert_eq!(samples_for(span, EXPORT_SAMPLE_RATE), 47_999);
    }

    /// The rate of the user's files is 44.1 kHz, which does not divide 90000.
    #[test]
    fn an_awkward_rate_still_counts_whole_samples() {
        assert_eq!(samples_for(Ticks::from_secs(1), 44_100), 44_100);
        // 90000 / 44100 is not a whole number of ticks per sample.
        let one_sample = ticks_for(1, 44_100);
        assert_eq!(one_sample, Ticks(2), "90000/44100 floors to 2 ticks");
    }

    #[test]
    fn a_span_reports_the_length_it_reads() {
        let span = AudioSpan {
            source: PathBuf::from("take.mp4"),
            source_in: Ticks::from_secs(2),
            source_out: Ticks::from_secs(5),
            at: Ticks::from_secs(10),
        };
        assert_eq!(span.duration(), Ticks::from_secs(3));
    }

    /// A backwards range reads nothing instead of a negative length.
    #[test]
    fn a_backwards_span_reads_nothing() {
        let span = AudioSpan {
            source: PathBuf::from("take.mp4"),
            source_in: Ticks::from_secs(5),
            source_out: Ticks::from_secs(2),
            at: Ticks::ZERO,
        };
        assert_eq!(span.duration(), Ticks::ZERO);
    }
}
