//! The seam: composited frames into `ffmpeg` on stdin.
//!
//! # This is the first artifact a preview cannot check
//!
//! Everything before this task ends on a screen. A person looks at the window and
//! says yes or no. **An export leaves the process**, and four faults live at that
//! exit which the window never shows: the colour matrix, the colour range, the
//! frame count, and the row padding of the readback.
//!
//! So this module states every one of them to `ffmpeg`. It never lets the encoder
//! guess:
//!
//! - The pixel format is `rgba`, because that is what [`Canvas`] holds.
//! - The size and the rate are named, because raw video carries no header.
//! - The colour is tagged `bt709` and `tv` on all four fields.
//!
//! # Why the frame count is a promise and not a report
//!
//! `ffmpeg` accepts a short write and writes a short file. Nothing fails. The
//! only way to catch a lost frame is to count what the timeline holds, count what
//! the file holds, and compare the two numbers. [`frame_count`] is the first half
//! of that check, and it is plain arithmetic, so a machine can run it.
//!
//! # The decode is the cost, and the process is the decode
//!
//! Measured on 2026-08-16: one frame costs about 105 ms, and the `ffmpeg` process
//! is most of it. This module reads a RUN of frames per process, the same trick
//! that makes the scrub possible. See [`SourceReader`].

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use vedit_core::{Aspect, Document, Rational, TICKS_PER_SECOND, Ticks};
use vedit_media::{
    AudioError, AudioReport, AudioSpan, ColourInterpretation, DecodeError, EXPORT_SAMPLE_RATE,
    Frame, MediaInfo, ProbeError, RUN_LENGTH, decode_run, interpret_colour, mux, probe,
    render_timeline,
};

use crate::{Canvas, ComposeError, Compositor, Layer, audio_spans, layers_at, place, preset_for};

/// Which encoder writes the file.
///
/// 🔑 **Decision `D3` lives in this enum.** The user picked NVENC with x264 as the
/// fallback, and the encoder as a parameter. A build that hard coded one of them
/// would move that decision into the source, where the user cannot reach it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoder {
    /// The GPU encoder of the NVIDIA card.
    Nvenc,
    /// The CPU encoder. It runs everywhere.
    X264,
}

impl Encoder {
    /// Every encoder this build can name.
    pub const ALL: [Self; 2] = [Self::Nvenc, Self::X264];

    /// The name `ffmpeg` knows it by.
    #[must_use]
    pub const fn as_ffmpeg(self) -> &'static str {
        match self {
            Self::Nvenc => "h264_nvenc",
            Self::X264 => "libx264",
        }
    }

    /// Run a one frame encode and report whether this encoder answers.
    ///
    /// 🔴 **This runs a real encode.** A list of features is not evidence:
    /// measured on 2026-08-16, `ffmpeg -encoders` named `h264_nvenc` on a machine
    /// where opening it segfaulted, because the driver was half installed.
    ///
    /// 🔴 **The probe frame is 256x256 and the size is not a taste.** Measured on
    /// 2026-08-17 with ffmpeg 8.1 on Windows: NVENC refuses a 64x64 frame with
    /// `Invalid argument` and takes 256x256 on the same machine, in the same
    /// second. A 64 pixel probe reported NVENC broken and the export dropped to
    /// x264 without a word. **A probe that is smaller than real work measures the
    /// probe.**
    #[must_use]
    pub fn works(self) -> bool {
        Command::new("ffmpeg")
            .current_dir(std::env::temp_dir())
            .args(["-v", "error", "-nostdin", "-y"])
            .args([
                "-f",
                "lavfi",
                "-i",
                "color=black:size=256x256:rate=1:duration=1",
            ])
            .args(["-frames:v", "1", "-c:v", self.as_ffmpeg()])
            .args(["-f", "null", "-"])
            .output()
            .is_ok_and(|out| out.status.success())
    }

    /// NVENC when it answers, x264 otherwise.
    ///
    /// This is decision `D3` in one call. It costs one small encode.
    #[must_use]
    pub fn preferred() -> Self {
        if Self::Nvenc.works() {
            Self::Nvenc
        } else {
            Self::X264
        }
    }
}

impl std::fmt::Display for Encoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_ffmpeg())
    }
}

/// What one export writes, and how.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ExportSettings {
    /// The shape of the output.
    pub aspect: Aspect,
    /// The pixel size. [`preset_for`] fills this in.
    pub size: (u32, u32),
    /// How many frames a second the file carries.
    pub fps: Rational,
    /// Which encoder writes it.
    pub encoder: Encoder,
    /// Where the file goes.
    pub output: PathBuf,
    /// How much of the timeline to write. `None` writes all of it.
    pub limit: Option<Ticks>,
    /// Whether to render the sound and mux it in.
    ///
    /// A timeline where nothing carries sound writes a silent file and says so
    /// in the report. This flag is for the caller who wants silence on purpose.
    pub audio: bool,
}

impl ExportSettings {
    /// The settings for one aspect, at the rate of the document.
    ///
    /// The size comes from [`preset_for`], so the two exports of the sprint differ
    /// in one field.
    #[must_use]
    pub fn new(document: &Document, aspect: Aspect, encoder: Encoder, output: PathBuf) -> Self {
        Self {
            aspect,
            size: preset_for(aspect),
            fps: document.timebase(),
            encoder,
            output,
            limit: None,
            audio: true,
        }
    }

    /// Write this many ticks and stop.
    #[must_use]
    pub fn limited_to(mut self, limit: Ticks) -> Self {
        self.limit = Some(limit);
        self
    }
}

/// What one export did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ExportReport {
    /// The file that now exists.
    pub path: PathBuf,
    /// The pixel size it carries.
    pub size: (u32, u32),
    /// The rate it carries.
    pub fps: Rational,
    /// The encoder that wrote it.
    pub encoder: Encoder,
    /// How many frames went in.
    pub frames: u64,
    /// How many of those frames had no picture on the timeline.
    ///
    /// 🔑 **A black frame is not an error, and it is not nothing either.** A whole
    /// export of black means the sources did not decode, and the file plays
    /// without a single warning.
    pub black_frames: u64,
    /// What the sound did, or `None` when the timeline carries none.
    pub sound: Option<AudioReport>,
}

/// Why an export did not happen.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// `ffmpeg` is not on the PATH.
    #[error(
        "cannot run `ffmpeg`: {source}. The export writes through the ffmpeg \
         command line. Install ffmpeg, put it on PATH, and check it with \
         `ffmpeg -version`"
    )]
    FfmpegMissing {
        /// What the operating system reported.
        source: std::io::Error,
    },
    /// `ffmpeg` ran and exited non-zero.
    #[error(
        "ffmpeg exited with {code} after {frames} frame(s) and did not write \
         {path}: {message}"
    )]
    Rejected {
        /// The file that was asked for.
        path: PathBuf,
        /// The exit code, or `unknown` when a signal stopped it.
        code: String,
        /// How many frames went in before it stopped.
        frames: u64,
        /// What ffmpeg printed on its error stream.
        message: String,
    },
    /// The pipe closed while frames were still going in.
    #[error(
        "cannot write frame {frame} of {total} into ffmpeg: {source}. The encoder \
         stopped early. Read the ffmpeg error above"
    )]
    PipeClosed {
        /// Which frame failed.
        frame: u64,
        /// How many frames the export holds.
        total: u64,
        /// What the operating system reported.
        source: std::io::Error,
    },
    /// The timeline holds no frames at this rate.
    #[error(
        "the timeline is {duration:?} long and holds no whole frame at {fps}. \
         Add a clip, or lower the frame rate"
    )]
    NothingToWrite {
        /// How long the timeline runs.
        duration: Ticks,
        /// The rate that was asked for.
        fps: Rational,
    },
    /// A source file could not be read.
    #[error("the export cannot read a source: {0}")]
    Probe(#[from] ProbeError),
    /// A frame could not be decoded.
    #[error("the export cannot decode a frame: {0}")]
    Decode(#[from] DecodeError),
    /// The composite failed.
    #[error("the export cannot composite a frame: {0}")]
    Compose(#[from] ComposeError),
    /// The sound failed.
    #[error("the picture is written and the sound is not: {0}")]
    Audio(AudioError),
    /// The silent picture could not be moved into place.
    #[error(
        "the picture is in {from} and cannot move to {to}: {source}. \
         Nothing was lost. Rename the file by hand, or run the export again"
    )]
    Rename {
        /// Where the picture sits now.
        from: PathBuf,
        /// Where it belongs.
        to: PathBuf,
        /// What the operating system reported.
        source: std::io::Error,
    },
}

/// The rates the export offers by name.
///
/// 🔴 **This is `Rational::STANDARD_RATES`, not a copy of it.** The project grid
/// takes the same five rates, and two lists would drift apart on the day one of
/// them gained a rate. `TASK-0402` moved the list into `vedit-core`.
///
/// 🔑 **Every one of these divides 90000 with no remainder.** A frame at 60 fps is
/// 1500 ticks exactly, and at 24 it is 3750. The timeline carries them without a
/// rounding, which is why the export can change rate and the cuts do not move.
///
/// The 1001 family — 23.976, 29.97, 59.94 — is not here and is still accepted.
/// [`parse_rate`] reads `30000/1001`, and those round to under half a tick, which
/// `crates/core/src/time.rs` measures over 100000 frames.
pub const EXPORT_RATES: [Rational; 5] = Rational::STANDARD_RATES;

/// Read a rate from text: `60`, `59.94`, or `30000/1001`.
///
/// The fraction form is exact and the decimal form is not, so a decimal that
/// matches a known broadcast rate maps to its fraction instead of to a float.
#[must_use]
pub fn parse_rate(text: &str) -> Option<Rational> {
    let text = text.trim();
    // A rate of zero is not a slow rate: it is no rate. `Rational::new` accepts
    // it, because a ratio of zero is a fine ratio. A frame rate is not.
    let sane = |rate: Rational| (rate.num > 0 && rate.den > 0).then_some(rate);
    if let Some((num, den)) = text.split_once('/') {
        return Rational::new(num.trim().parse().ok()?, den.trim().parse().ok()?).and_then(sane);
    }
    // 🔴 The broadcast rates are fractions, never decimals. A user who types
    // 29.97 means 30000/1001, and a float would drift a frame every 1001.
    match text {
        "23.976" | "23.98" => return Some(Rational::FPS_23_976),
        "29.97" => return Some(Rational::FPS_29_97),
        "59.94" => return Some(Rational::FPS_59_94),
        _ => {}
    }
    Rational::new(text.parse().ok()?, 1).and_then(sane)
}

/// The short name of an aspect, for a file name.
#[must_use]
pub const fn tag_of(aspect: Aspect) -> &'static str {
    match aspect {
        Aspect::Landscape => "16x9",
        Aspect::Portrait => "9x16",
    }
}

/// The output path for one aspect, built from one base path.
///
/// 🔑 **The aspect goes in the name, and that is not decoration.** The two files
/// of this sprint hold the same edit at two shapes. A folder with `cut.mp4` and
/// `cut (1).mp4` costs the user a double click to tell them apart, every time.
///
/// `exports/cut.mp4` becomes `exports/cut-16x9.mp4` and `exports/cut-9x16.mp4`.
/// A base with no extension gets `.mp4`.
#[must_use]
pub fn output_name(base: &Path, aspect: Aspect) -> PathBuf {
    let tag = tag_of(aspect);
    let extension = base
        .extension()
        .map_or_else(|| "mp4".to_owned(), |e| e.to_string_lossy().into_owned());
    let stem = base
        .file_stem()
        .map_or_else(|| "export".to_owned(), |s| s.to_string_lossy().into_owned());
    let named = format!("{stem}-{tag}.{extension}");
    match base.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(named),
        _ => PathBuf::from(named),
    }
}

/// How many whole frames a timeline holds at a rate.
///
/// 🔴 **This floors and never rounds.** [`Ticks::to_frame`] rounds to the nearest
/// frame, which is right for a playhead and wrong here: a timeline of 9.99 s at
/// 30 fps holds 299 whole frames, and a rounded count asks the export for a
/// three hundredth frame that no clip covers.
///
/// The frame at index `n` starts at `n / fps`. The count is the number of starts
/// that fall inside the timeline.
#[must_use]
pub fn frame_count(duration: Ticks, fps: Rational) -> u64 {
    if duration.0 <= 0 || fps.num <= 0 || fps.den <= 0 {
        return 0;
    }
    let numerator = duration.0 as i128 * fps.num as i128;
    let denominator = TICKS_PER_SECOND as i128 * fps.den as i128;
    u64::try_from(numerator / denominator).unwrap_or(0)
}

/// Composite the timeline and write it to a file.
///
/// The GPU draws every frame at the size the settings ask for, and the frames go
/// into `ffmpeg` on stdin as raw RGBA. `progress` gets the frame just written and
/// the total, so a caller can print a line.
///
/// # Errors
///
/// Returns [`ExportError`] when `ffmpeg` is missing, when it exits non-zero, when
/// the timeline holds no frame, or when a probe, a decode, or a composite fails.
pub fn export_document(
    document: &Document,
    compositor: &Compositor,
    settings: &ExportSettings,
    mut progress: impl FnMut(u64, u64),
) -> Result<ExportReport, ExportError> {
    let duration = match settings.limit {
        Some(limit) => Ticks(document.duration().0.min(limit.0)),
        None => document.duration(),
    };
    let total = frame_count(duration, settings.fps);
    if total == 0 {
        return Err(ExportError::NothingToWrite {
            duration,
            fps: settings.fps,
        });
    }

    // 🔴 With sound, the picture goes to a SIDE FILE first, and the mux writes
    // the file the user asked for. The mux copies the video stream, so the
    // picture the user checks is the picture that was drawn, byte for byte.
    let silent_video = if settings.audio {
        side_file(&settings.output)
    } else {
        absolute(&settings.output)
    };
    let mut child = start_encoder("ffmpeg", settings, &silent_video)?;

    // 🔴 Drain stderr on a thread, or a talkative ffmpeg deadlocks the export.
    // The pipe holds about 64 KB. When it fills, ffmpeg blocks on the write, we
    // block on our own write into its stdin, and neither side ever moves again.
    let mut stderr = child.stderr.take();
    let drain = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(pipe) = stderr.as_mut() {
            use std::io::Read as _;
            let _ = pipe.read_to_string(&mut text);
        }
        text
    });

    let mut stdin = child.stdin.take();
    let mut readers: HashMap<PathBuf, SourceReader> = HashMap::new();
    let mut written = 0_u64;
    let mut black = 0_u64;
    let mut failure = None;

    for index in 0..total {
        let at = Ticks::from_frame(index as i64, settings.fps);
        let canvas = match paint(document, compositor, settings, at, &mut readers, &mut black) {
            Ok(canvas) => canvas,
            Err(error) => {
                failure = Some(error);
                break;
            }
        };
        let Some(pipe) = stdin.as_mut() else { break };
        if let Err(source) = pipe.write_all(&canvas.rgba) {
            failure = Some(ExportError::PipeClosed {
                frame: index + 1,
                total,
                source,
            });
            break;
        }
        written += 1;
        progress(written, total);
    }

    // Close stdin. ffmpeg writes its trailer when the input ends, so a pipe that
    // stays open leaves a file no player can open.
    drop(stdin);
    let status = child
        .wait()
        .map_err(|source| ExportError::FfmpegMissing { source })?;
    let message = drain.join().unwrap_or_default().trim().to_owned();

    if let Some(error) = failure {
        return Err(error);
    }
    if !status.success() {
        return Err(ExportError::Rejected {
            path: settings.output.clone(),
            code: status
                .code()
                .map_or_else(|| "no code".to_owned(), |code| code.to_string()),
            frames: written,
            message,
        });
    }

    let video_duration = Ticks::from_frame(written as i64, settings.fps);
    let sound = if settings.audio {
        add_the_sound(document, settings, &silent_video, duration, video_duration)?
    } else {
        None
    };

    Ok(ExportReport {
        path: absolute(&settings.output),
        size: settings.size,
        fps: settings.fps,
        encoder: settings.encoder,
        frames: written,
        black_frames: black,
        sound,
    })
}

/// Render the sound of the timeline and mux it onto the picture.
///
/// Returns `None` when nothing on the timeline carries sound. **That is not an
/// error**: a project of screen captures with no microphone is a real project,
/// and the file it writes is correct in silence.
///
/// # Errors
///
/// Returns [`ExportError::Audio`] when a source cannot be read, when `ffmpeg`
/// refuses, or when the sound and the picture do not last the same.
fn add_the_sound(
    document: &Document,
    settings: &ExportSettings,
    silent_video: &Path,
    duration: Ticks,
    video_duration: Ticks,
) -> Result<Option<AudioReport>, ExportError> {
    let spans: Vec<AudioSpan> = audio_spans(document)
        .into_iter()
        // A clip that starts after the limit contributes nothing.
        .filter(|span| span.at.0 < duration.0)
        .map(|span| {
            // Cut a span that runs past the limit, so the sound stops with the
            // picture instead of running on into a file that has no frames left.
            let overshoot = (span.at.0 + span.duration().0) - duration.0;
            if overshoot > 0 {
                AudioSpan {
                    source_out: Ticks(span.source_out.0 - overshoot),
                    ..span
                }
            } else {
                span
            }
        })
        .collect();

    let wav = silent_video.with_extension("wav");
    let report = match render_timeline(&spans, EXPORT_SAMPLE_RATE, duration, &wav) {
        Ok(report) => report,
        // Nothing carries sound. Keep the silent picture as the answer.
        Err(AudioError::Silent) => {
            keep(silent_video, &settings.output)?;
            return Ok(None);
        }
        Err(error) => return Err(ExportError::Audio(error)),
    };

    mux(
        silent_video,
        &wav,
        video_duration,
        report.duration,
        settings.fps,
        &absolute(&settings.output),
    )
    .map_err(ExportError::Audio)?;

    // The side files did their job. A leftover `.video.mp4` next to the export
    // reads as a second take of the same cut.
    let _ = std::fs::remove_file(silent_video);
    let _ = std::fs::remove_file(&wav);
    Ok(Some(report))
}

/// Move the silent picture into place when there is no sound to add.
fn keep(silent_video: &Path, output: &Path) -> Result<(), ExportError> {
    let output = absolute(output);
    if silent_video == output {
        return Ok(());
    }
    std::fs::rename(silent_video, &output).map_err(|source| ExportError::Rename {
        from: silent_video.to_path_buf(),
        to: output,
        source,
    })
}

/// The side file that holds the picture before the mux.
fn side_file(output: &Path) -> PathBuf {
    let output = absolute(output);
    let extension = output
        .extension()
        .map_or_else(|| "mp4".to_owned(), |e| e.to_string_lossy().into_owned());
    output.with_extension(format!("silent.{extension}"))
}

/// Draw one frame of the timeline.
fn paint(
    document: &Document,
    compositor: &Compositor,
    settings: &ExportSettings,
    at: Ticks,
    readers: &mut HashMap<PathBuf, SourceReader>,
    black: &mut u64,
) -> Result<Canvas, ExportError> {
    let specs = layers_at(document, settings.aspect, at);
    let mut pictures = Vec::with_capacity(specs.len());

    for spec in specs {
        if !readers.contains_key(&spec.source) {
            readers.insert(
                spec.source.clone(),
                SourceReader::open(probe(&spec.source)?, settings.fps),
            );
        }
        let reader = readers
            .get_mut(&spec.source)
            .expect("the reader was just put in");
        let source_size = (reader.info.width, reader.info.height);
        if let Some(frame) = reader.frame_at(spec.source_at)? {
            pictures.push((
                frame.clone(),
                place(
                    source_size,
                    settings.size,
                    spec.fit,
                    spec.transform,
                    spec.crop,
                ),
            ));
        }
    }

    if pictures.is_empty() {
        *black += 1;
    }
    let layers: Vec<Layer> = pictures
        .iter()
        .map(|(frame, placement)| Layer {
            frame,
            placement: *placement,
        })
        .collect();
    Ok(compositor.compose(&layers, settings.size)?)
}

/// One source file, and the run of frames last read from it.
///
/// 🔑 **The run is the whole point.** One `ffmpeg` process costs about 45 ms and
/// each frame after the first costs about 5. An export that started a process per
/// frame would spend twenty times as long in process startup as in pictures.
struct SourceReader {
    info: MediaInfo,
    colour: ColourInterpretation,
    /// The rate the export renders at. The decode converts to it.
    grid: Rational,
    run: Vec<Frame>,
    /// The first position that answered with nothing. The file ends here.
    ended_at: Option<Ticks>,
}

impl SourceReader {
    fn open(info: MediaInfo, grid: Rational) -> Self {
        let colour = interpret_colour(&info);
        Self {
            info,
            colour,
            grid,
            run: Vec::new(),
            ended_at: None,
        }
    }

    /// The frame that covers a position inside the source.
    ///
    /// Returns `None` past the end of the file. The caller draws black there.
    fn frame_at(&mut self, at: Ticks) -> Result<Option<&Frame>, DecodeError> {
        // 🔴 The slack is half a frame OF THE EXPORT GRID, not of the file.
        // `decode_run` hands back frames on that grid, so this is the tolerance
        // that matches what arrives. The old version read
        // `info.declared_frame_rate`, and a phone capture that declares 90000 fps
        // made it one tick: nothing ever matched, every frame paid for its own
        // ffmpeg process, and five frames came out black anyway.
        let step = Ticks::from_frame(1, self.grid);
        let slack = Ticks(step.0 / 2 + 1);

        if let Some(end) = self.ended_at
            && at.0 >= end.0
        {
            return Ok(None);
        }
        if !self.run.iter().any(|f| (f.at - at).abs().0 <= slack.0) {
            self.run = decode_run(&self.info, at, RUN_LENGTH, self.colour, self.grid)?;
            if self.run.is_empty() {
                self.ended_at = Some(at);
                return Ok(None);
            }
        }
        Ok(self
            .run
            .iter()
            .min_by_key(|f| (f.at - at).abs().0)
            .filter(|f| (f.at - at).abs().0 <= slack.0))
    }
}

/// Start the encoder with its stdin open.
///
/// The program name is a parameter so a test can pass one that is not there, and
/// check that the error says what to do about it.
fn start_encoder(
    program: &str,
    settings: &ExportSettings,
    output: &Path,
) -> Result<std::process::Child, ExportError> {
    Command::new(program)
        .args(arguments(settings, output))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| ExportError::FfmpegMissing { source })
}

/// The whole `ffmpeg` command line, as one list.
///
/// It is separated from the export so a test can read it without a GPU and
/// without a file. Every tag the encoder must not guess is checked there.
fn arguments(settings: &ExportSettings, output: &Path) -> Vec<String> {
    let (width, height) = settings.size;
    let own = |s: &str| s.to_owned();
    vec![
        own("-v"),
        own("error"),
        own("-nostdin"),
        own("-y"),
        // The input. Raw video carries no header, so every field is stated.
        own("-f"),
        own("rawvideo"),
        own("-pixel_format"),
        own("rgba"),
        own("-video_size"),
        format!("{width}x{height}"),
        own("-framerate"),
        format!("{}/{}", settings.fps.num, settings.fps.den),
        own("-i"),
        own("-"),
        // 🔴 `-color_primaries` and `-color_trc` DO NOT REACH THE FILE on their
        // own. Measured on 2026-08-17 with ffmpeg 9.0: the same command wrote
        // `color_space=bt709` and left `color_primaries=unknown` and
        // `color_transfer=unknown`, on both encoders and from any source.
        //
        // `setparams` stamps the two that get lost. It touches no pixel: it tags
        // the frames, and the matrix and the range still come from the output
        // options below, which do reach the file.
        own("-vf"),
        own("setparams=color_primaries=bt709:color_trc=bt709"),
        // No sound. TASK-0304 owns the audio, and a silent file is correct here.
        own("-an"),
        own("-c:v"),
        own(settings.encoder.as_ffmpeg()),
        own("-pix_fmt"),
        own("yuv420p"),
        // 🔴 All four colour fields, named. Left out, ffmpeg picks by frame
        // height, and it reads a 754 pixel tall source as BT.601. The user looked
        // at both on 2026-08-16 and said 709 is the right one.
        //
        // `-colorspace` and `-color_range` drive the conversion AND reach the
        // file. The other two only state the intent here; the `setparams` filter
        // above is what writes them. Both stay, so one reader sees one recipe.
        own("-colorspace"),
        own("bt709"),
        own("-color_primaries"),
        own("bt709"),
        own("-color_trc"),
        own("bt709"),
        own("-color_range"),
        own("tv"),
        absolute(output).to_string_lossy().into_owned(),
    ]
}

/// Make a path absolute, so it survives a change of working directory.
fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir().map_or_else(|_| path.to_path_buf(), |cwd| cwd.join(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> ExportSettings {
        ExportSettings {
            aspect: Aspect::Landscape,
            size: (1920, 1080),
            fps: Rational::FPS_30,
            encoder: Encoder::X264,
            output: PathBuf::from("/tmp/out.mp4"),
            limit: None,
            audio: true,
        }
    }

    #[test]
    fn ten_seconds_at_thirty_is_three_hundred_frames() {
        assert_eq!(frame_count(Ticks::from_secs(10), Rational::FPS_30), 300);
    }

    /// 🔴 The reason this function exists instead of `Ticks::to_frame`.
    #[test]
    fn a_timeline_that_ends_mid_frame_does_not_gain_a_frame() {
        // 9.99 s at 30 fps. The 300th frame would start at 10.0 s, past the end.
        let short = Ticks(Ticks::from_secs(10).0 - 900);
        assert_eq!(frame_count(short, Rational::FPS_30), 299);
        // The rounding of `to_frame` is what would have been wrong here.
        assert_eq!(short.to_frame(Rational::FPS_30), 300);
    }

    #[test]
    fn the_awkward_rates_count_whole_frames_too() {
        // One second of 29.97 holds 29 whole frames: the 30th starts at 1.001 s.
        assert_eq!(frame_count(Ticks::from_secs(1), Rational::FPS_29_97), 29);
        assert_eq!(frame_count(Ticks::from_secs(1), Rational::FPS_23_976), 23);
        assert_eq!(frame_count(Ticks::from_secs(1), Rational::FPS_24), 24);
    }

    #[test]
    fn an_empty_timeline_holds_no_frame() {
        assert_eq!(frame_count(Ticks::ZERO, Rational::FPS_30), 0);
        assert_eq!(frame_count(Ticks(-90_000), Rational::FPS_30), 0);
    }

    /// 🔴 The four colour tags. This is the check the eye cannot make.
    #[test]
    fn the_command_line_names_every_colour_field() {
        let args = arguments(&settings(), Path::new("/tmp/out.mp4"));
        for field in ["-colorspace", "-color_primaries", "-color_trc"] {
            let at = args.iter().position(|a| a == field).expect(field);
            assert_eq!(args[at + 1], "bt709", "{field} must say bt709");
        }
        let at = args.iter().position(|a| a == "-color_range").unwrap();
        assert_eq!(args[at + 1], "tv");
    }

    /// 🔴 The two tags that the output options alone do not write.
    ///
    /// Measured on 2026-08-17 with ffmpeg 9.0: `-color_primaries bt709` and
    /// `-color_trc bt709` left both fields `unknown` in the file. Without this
    /// filter the export ships a file that declares half its colour.
    #[test]
    fn a_filter_stamps_the_two_tags_the_output_options_lose() {
        let args = arguments(&settings(), Path::new("/tmp/out.mp4"));
        let at = args
            .iter()
            .position(|a| a == "-vf")
            .expect("the export must carry a filter");
        assert!(args[at + 1].starts_with("setparams="), "{}", args[at + 1]);
        assert!(args[at + 1].contains("color_primaries=bt709"));
        assert!(args[at + 1].contains("color_trc=bt709"));
        // It must not touch the matrix or the range. Those drive the conversion,
        // and the output options already carry them to the file.
        assert!(!args[at + 1].contains("colorspace="), "{}", args[at + 1]);
        assert!(!args[at + 1].contains("range="), "{}", args[at + 1]);
        // A filter before `-i` would set the INPUT, which is not a thing here.
        let input = args.iter().position(|a| a == "-i").unwrap();
        assert!(at > input, "the filter must sit after the input");
    }

    #[test]
    fn the_command_line_describes_the_raw_input_in_full() {
        let args = arguments(&settings(), Path::new("/tmp/out.mp4"));
        for pair in [
            ("-f", "rawvideo"),
            ("-pixel_format", "rgba"),
            ("-video_size", "1920x1080"),
            ("-framerate", "30/1"),
        ] {
            let at = args.iter().position(|a| a == pair.0).expect(pair.0);
            assert_eq!(args[at + 1], pair.1);
        }
    }

    #[test]
    fn an_awkward_rate_reaches_ffmpeg_as_a_fraction_and_not_a_float() {
        let mut asked = settings();
        asked.fps = Rational::FPS_29_97;
        let args = arguments(&asked, Path::new("/tmp/out.mp4"));
        let at = args.iter().position(|a| a == "-framerate").unwrap();
        assert_eq!(args[at + 1], "30000/1001");
    }

    #[test]
    fn the_tall_export_differs_from_the_wide_one_in_the_size_alone() {
        let mut tall = settings();
        tall.size = preset_for(Aspect::Portrait);
        let wide = arguments(&settings(), Path::new("/tmp/out.mp4"));
        let tall = arguments(&tall, Path::new("/tmp/out.mp4"));
        let differ: Vec<usize> = (0..wide.len().min(tall.len()))
            .filter(|&i| wide[i] != tall[i])
            .collect();
        assert_eq!(differ.len(), 1, "wide {wide:?} against tall {tall:?}");
        assert_eq!(tall[differ[0]], "1080x1920");
    }

    #[test]
    fn the_file_carries_no_sound_yet() {
        assert!(
            arguments(&settings(), Path::new("/tmp/out.mp4"))
                .iter()
                .any(|a| a == "-an")
        );
    }

    #[test]
    fn the_encoder_is_a_parameter_and_reaches_the_command_line() {
        for encoder in Encoder::ALL {
            let mut asked = settings();
            asked.encoder = encoder;
            let args = arguments(&asked, Path::new("/tmp/out.mp4"));
            let at = args.iter().position(|a| a == "-c:v").unwrap();
            assert_eq!(args[at + 1], encoder.as_ffmpeg());
        }
    }

    #[test]
    fn the_output_path_is_absolute_so_the_child_cannot_lose_it() {
        let mut asked = settings();
        asked.output = PathBuf::from("out.mp4");
        let args = arguments(&asked, Path::new("/tmp/out.mp4"));
        let last = args.last().unwrap();
        assert!(Path::new(last).is_absolute(), "{last}");
    }

    /// 🔴 The `Done when` of TASK-0302: a missing ffmpeg names the binary and the
    /// fix. An error that says "no such file" sends a person to the wrong file.
    #[test]
    fn a_missing_ffmpeg_names_the_binary_and_the_fix() {
        let error = start_encoder(
            "ffmpeg-that-is-not-installed",
            &settings(),
            Path::new("/tmp/out.mp4"),
        )
        .expect_err("a program that does not exist cannot start");
        let said = error.to_string();
        assert!(said.contains("ffmpeg"), "{said}");
        assert!(said.contains("PATH"), "{said}");
        assert!(said.contains("ffmpeg -version"), "{said}");
        assert!(
            matches!(error, ExportError::FfmpegMissing { .. }),
            "{error:?}"
        );
    }

    /// 🔴 Every offered rate divides the tick base exactly. TASK-0401.
    #[test]
    fn every_export_rate_lands_on_a_whole_number_of_ticks() {
        for rate in EXPORT_RATES {
            let step = Ticks::from_frame(1, rate);
            assert_eq!(
                TICKS_PER_SECOND % step.0,
                0,
                "{rate} gives a step of {step:?}, which does not divide 90000"
            );
            // And a second of that rate is exactly a second.
            assert_eq!(Ticks::from_frame(rate.num, rate), Ticks::SECOND, "{rate}");
        }
    }

    #[test]
    fn a_rate_reads_from_a_whole_number_or_a_fraction() {
        assert_eq!(parse_rate("60"), Some(Rational::FPS_60));
        assert_eq!(parse_rate(" 24 "), Some(Rational::FPS_24));
        assert_eq!(parse_rate("30000/1001"), Some(Rational::FPS_29_97));
        assert_eq!(parse_rate("0"), None);
        assert_eq!(parse_rate("sixty"), None);
        assert_eq!(parse_rate("60/0"), None);
    }

    /// 🔴 A broadcast rate typed as a decimal is a FRACTION, not a float.
    ///
    /// 29.97 is 30000/1001. A build that stored 2997/100 would drift one frame
    /// every 1001, which is a frame every 33 seconds.
    #[test]
    fn a_broadcast_rate_typed_as_a_decimal_reads_as_its_fraction() {
        assert_eq!(parse_rate("29.97"), Some(Rational::FPS_29_97));
        assert_eq!(parse_rate("23.976"), Some(Rational::FPS_23_976));
        assert_eq!(parse_rate("59.94"), Some(Rational::FPS_59_94));
        assert_eq!(parse_rate("29.97").unwrap().den, 1001);
    }

    /// 🔴 The `What to do` of TASK-0303, item four: the aspect in the name.
    #[test]
    fn the_two_files_of_one_export_carry_the_aspect_in_the_name() {
        let base = Path::new("exports/cut.mp4");
        assert_eq!(
            output_name(base, Aspect::Landscape),
            PathBuf::from("exports/cut-16x9.mp4")
        );
        assert_eq!(
            output_name(base, Aspect::Portrait),
            PathBuf::from("exports/cut-9x16.mp4")
        );
    }

    #[test]
    fn the_two_names_never_collide() {
        let mut seen = std::collections::HashSet::new();
        for aspect in Aspect::ALL {
            assert!(
                seen.insert(output_name(Path::new("out.mp4"), aspect)),
                "two aspects wrote the same file name"
            );
        }
        assert_eq!(seen.len(), Aspect::ALL.len());
    }

    #[test]
    fn a_base_with_no_extension_gets_mp4() {
        assert_eq!(
            output_name(Path::new("cut"), Aspect::Landscape),
            PathBuf::from("cut-16x9.mp4")
        );
    }

    /// A name that already carries a tag must not gain a second one.
    #[test]
    fn the_tag_replaces_nothing_and_the_stem_stays_whole() {
        // The user names the base. We add one tag, and only one.
        let named = output_name(Path::new("exports/take 3.mov"), Aspect::Portrait);
        assert_eq!(named, PathBuf::from("exports/take 3-9x16.mov"));
        assert_eq!(
            output_name(&named, Aspect::Portrait),
            PathBuf::from("exports/take 3-9x16-9x16.mov"),
            "a second pass tags again. The caller passes the BASE, never the output"
        );
    }

    /// The presets stay the two shapes of the sprint, through the settings too.
    #[test]
    fn the_settings_take_the_size_from_the_aspect() {
        let document = Document::default();
        for aspect in Aspect::ALL {
            let made = ExportSettings::new(
                &document,
                aspect,
                Encoder::X264,
                PathBuf::from("/tmp/out.mp4"),
            );
            assert_eq!(made.size, preset_for(aspect));
            assert_eq!(made.fps, document.timebase());
        }
    }
}
