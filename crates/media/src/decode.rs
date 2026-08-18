//! One frame, out of a file, as RGBA.
//!
//! # The colour trap, measured
//!
//! `CLAUDE.md` names it: BT.709 against BT.601, full range against limited. It is
//! not a subtle difference. Measured on 2026-08-16 on one frame of
//! `media/video-2.mp4`, decoded twice through the two matrices:
//!
//! > **1.513.934 of 4.000.000 bytes differ. That is 38 percent of the picture.**
//!
//! A file that declares its matrix leaves nothing to decide. **Three of three real
//! files on this machine declare nothing at all**, so this module has to assume,
//! and it says out loud what it assumed. See [`interpret_colour`].

use std::path::Path;
use std::process::Command;

use vedit_core::{Rational, TICKS_PER_SECOND, Ticks};

use crate::probe::MediaInfo;

/// How the luma and chroma of a file turn into red, green and blue.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColourMatrix {
    /// The HD matrix. Everything modern.
    Bt709,
    /// The SD matrix. DVD era content, and some phone output.
    Bt601,
}

impl ColourMatrix {
    /// The name `ffmpeg` uses for this matrix.
    const fn as_ffmpeg(self) -> &'static str {
        match self {
            Self::Bt709 => "bt709",
            Self::Bt601 => "bt601",
        }
    }
}

/// Whether black sits at 0 or at 16.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColourRange {
    /// 16 to 235. What almost every camera writes.
    Limited,
    /// 0 to 255.
    Full,
}

impl ColourRange {
    /// The name `ffmpeg` uses for this range.
    const fn as_ffmpeg(self) -> &'static str {
        match self {
            Self::Limited => "limited",
            Self::Full => "full",
        }
    }
}

/// How a file will be read, and whether the file said so or we guessed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ColourInterpretation {
    /// The matrix used to turn luma and chroma into colour.
    pub matrix: ColourMatrix,
    /// Where black and white sit.
    pub range: ColourRange,
    /// **`false` means the file said nothing and this is a guess.**
    ///
    /// The UI must show this. A guess that looks like a fact is how a project
    /// ships washed out.
    pub declared: bool,
}

/// Decide how to read the colour of a file.
///
/// # When the file declares nothing
///
/// It assumes **BT.709, limited range**, and marks the answer as a guess.
///
/// 🔑 **This differs on purpose from what `ffmpeg` does by itself.** Left alone,
/// `ffmpeg` picks the matrix from the frame height: BT.601 under 720 lines, BT.709
/// at or above. That rule comes from the DVD era. The three untagged files on this
/// machine are exports and screen captures at 460, 666 and 754 lines, and every
/// one of them was made by software that works in BT.709. Following the height
/// rule would read two of the three through the wrong matrix.
///
/// ⚠️ **A test cannot settle this. A person looking at a picture can**, which is
/// why the task that added this carries `eye: GLANCE`.
#[must_use]
pub fn interpret_colour(info: &MediaInfo) -> ColourInterpretation {
    let declared_matrix =
        info.color_space
            .as_deref()
            .and_then(|name| match name.to_ascii_lowercase().as_str() {
                "bt709" => Some(ColourMatrix::Bt709),
                "bt470bg" | "smpte170m" | "bt601" | "smpte240m" => Some(ColourMatrix::Bt601),
                _ => None,
            });
    let declared_range =
        info.color_range
            .as_deref()
            .and_then(|name| match name.to_ascii_lowercase().as_str() {
                "pc" | "full" | "jpeg" => Some(ColourRange::Full),
                "tv" | "limited" | "mpeg" => Some(ColourRange::Limited),
                _ => None,
            });

    ColourInterpretation {
        matrix: declared_matrix.unwrap_or(ColourMatrix::Bt709),
        range: declared_range.unwrap_or(ColourRange::Limited),
        declared: declared_matrix.is_some() && declared_range.is_some(),
    }
}

/// One decoded picture.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Red, green, blue and alpha, one byte each, row by row.
    pub rgba: Vec<u8>,
    /// Where on the source this frame was taken.
    pub at: Ticks,
    /// How the colour was read, and whether that was a guess.
    pub colour: ColourInterpretation,
}

impl std::fmt::Debug for Frame {
    /// Print the shape, never the pixels.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bytes", &self.rgba.len())
            .field("at", &self.at)
            .field("colour", &self.colour)
            .finish()
    }
}

/// Why a frame did not come back.
#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    /// `ffmpeg` is not on the PATH.
    #[error(
        "cannot run `ffmpeg`: {source}. Install ffmpeg and put it on PATH, \
         then check it with `ffmpeg -version`"
    )]
    FfmpegMissing {
        /// What the operating system reported.
        source: std::io::Error,
    },
    /// `ffmpeg` ran and refused.
    #[error("ffmpeg cannot decode {path} at {at:?}: {message}")]
    Rejected {
        /// The file.
        path: std::path::PathBuf,
        /// Where the caller asked for a frame.
        at: Ticks,
        /// What ffmpeg printed on its error stream.
        message: String,
    },
    /// The bytes that came back are not one frame of the size we expected.
    #[error(
        "ffmpeg returned {got} bytes for {path} and one {width}x{height} frame is \
         {expected}. The seek may sit past the end of the file"
    )]
    WrongSize {
        /// The file.
        path: std::path::PathBuf,
        /// Width in pixels.
        width: u32,
        /// Height in pixels.
        height: u32,
        /// How many bytes one frame needs.
        expected: usize,
        /// How many bytes came back.
        got: usize,
    },
}

/// Read one frame as RGBA.
///
/// The caller probes once and decodes many times, so the size and the colour tags
/// come from [`MediaInfo`] instead of a second probe per frame.
///
/// # Errors
///
/// Returns [`DecodeError`] when `ffmpeg` is missing, when it refuses the file, or
/// when the bytes do not make one frame of the expected size.
pub fn decode_frame(info: &MediaInfo, at: Ticks) -> Result<Frame, DecodeError> {
    decode_frame_as(info, at, interpret_colour(info))
}

/// Read one frame, and say how to read its colour.
///
/// The UI uses this to show the same frame through two matrices at once, so a
/// person can see which one is right.
///
/// # Errors
///
/// The same as [`decode_frame`].
pub fn decode_frame_as(
    info: &MediaInfo,
    at: Ticks,
    colour: ColourInterpretation,
) -> Result<Frame, DecodeError> {
    let expected = frame_bytes(info.width, info.height);
    // `scale` does the conversion. `out_range=full` because RGB has no limited
    // range: the swing must open all the way or the picture reads flat.
    let filter = format!(
        "scale=in_color_matrix={}:in_range={}:out_range=full",
        colour.matrix.as_ffmpeg(),
        colour.range.as_ffmpeg()
    );
    let seconds = seconds_text(at);

    let output = Command::new("ffmpeg")
        // See `probe::child_working_directory`: a child that works on the Windows
        // drive costs nine times as much, measured.
        .current_dir(crate::probe::child_working_directory())
        .args(["-v", "error", "-nostdin"])
        // Seeking before `-i` is fast, and ffmpeg has been frame accurate here
        // since 2.1. The fast path with its cache belongs to TASK-0204.
        .args(["-ss", &seconds])
        .arg("-i")
        .arg(crate::probe::absolute(&info.path))
        .args(["-frames:v", "1", "-vf", &filter])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .output()
        .map_err(|source| DecodeError::FfmpegMissing { source })?;

    if !output.status.success() {
        return Err(DecodeError::Rejected {
            path: info.path.clone(),
            at,
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    if output.stdout.len() != expected {
        return Err(DecodeError::WrongSize {
            path: info.path.clone(),
            width: info.width,
            height: info.height,
            expected,
            got: output.stdout.len(),
        });
    }

    Ok(Frame {
        width: info.width,
        height: info.height,
        rgba: output.stdout,
        at,
        colour,
    })
}

/// Read a run of frames that follow each other, in one call.
///
/// 🔑 **The fixed cost of a decode is the process, not the picture.** Measured on
/// 2026-08-16: one frame of 1418x754 costs about 105 ms, and the ffmpeg process by
/// itself accounts for most of it. Asking for a run spreads that cost over every
/// frame in the run, which is what makes a scrub possible at all.
///
/// `grid` is the rate the CALLER renders at, and ffmpeg converts to it. That is
/// decision `D2`: the file is never touched, and the read is what gets
/// normalised. A variable source and a constant one come back the same way.
///
/// The run stops early with whatever came back when the file ends inside it.
///
/// # Errors
///
/// The same as [`decode_frame`], except that a short answer is not an error: it
/// means the file ended.
pub fn decode_run(
    info: &MediaInfo,
    from: Ticks,
    count: u32,
    colour: ColourInterpretation,
    grid: Rational,
) -> Result<Vec<Frame>, DecodeError> {
    let one = frame_bytes(info.width, info.height);
    if one == 0 || count == 0 {
        return Ok(Vec::new());
    }
    let step = Ticks::from_frame(1, grid);
    if step.0 <= 0 {
        return Ok(Vec::new());
    }
    // 🔴 Align the read to the grid BEFORE seeking. `-ss` shifts the output to
    // zero, so the `fps` filter builds its grid from wherever we landed. An
    // unaligned seek puts every run on its own phase, and two runs of the same
    // clip would disagree about where a frame sits.
    let from = align_to_grid(from, grid);

    // 🔑 `D2` in one filter: ffmpeg hands back a CONSTANT grid, whatever the
    // file does. A variable source stops being the caller's problem, and the
    // stamping below stops being a guess.
    let filter = format!(
        "fps={}/{},scale=in_color_matrix={}:in_range={}:out_range=full",
        grid.num,
        grid.den,
        colour.matrix.as_ffmpeg(),
        colour.range.as_ffmpeg()
    );

    let output = Command::new("ffmpeg")
        .current_dir(crate::probe::child_working_directory())
        .args(["-v", "error", "-nostdin"])
        .args(["-ss", &seconds_text(from)])
        .arg("-i")
        .arg(crate::probe::absolute(&info.path))
        .args(["-frames:v", &count.to_string(), "-vf", &filter])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .output()
        .map_err(|source| DecodeError::FfmpegMissing { source })?;

    if !output.status.success() {
        return Err(DecodeError::Rejected {
            path: info.path.clone(),
            at: from,
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }

    // The frames come back on the grid we asked for, so this is exact and not a
    // reading of anything the file declares.
    let whole = output.stdout.len() / one;
    let mut frames = Vec::with_capacity(whole);
    for index in 0..whole {
        let start = index * one;
        frames.push(Frame {
            width: info.width,
            height: info.height,
            rgba: output.stdout[start..start + one].to_vec(),
            at: Ticks(from.0 + step.0 * index as i64),
            colour,
        });
    }
    Ok(frames)
}

/// The grid position at or before a tick.
///
/// It floors instead of rounding. A read that started half a frame late would
/// hand back the NEXT frame under the same stamp.
#[must_use]
pub fn align_to_grid(at: Ticks, grid: Rational) -> Ticks {
    if at.0 <= 0 || grid.num <= 0 || grid.den <= 0 {
        return Ticks::ZERO;
    }
    let index = (at.0 as i128 * grid.num as i128) / (TICKS_PER_SECOND as i128 * grid.den as i128);
    Ticks::from_frame(i64::try_from(index).unwrap_or(0), grid)
}

/// How many bytes one RGBA frame needs.
#[must_use]
pub const fn frame_bytes(width: u32, height: u32) -> usize {
    width as usize * height as usize * 4
}

/// Write a tick position as seconds for `ffmpeg`, with no float on the way.
///
/// `ffmpeg` reads `3.500000`. The two halves are computed as integers, so the
/// position never picks up a rounding it did not ask for.
#[must_use]
pub fn seconds_text(at: Ticks) -> String {
    let negative = at.0 < 0;
    let ticks = at.0.saturating_abs();
    let whole = ticks / TICKS_PER_SECOND;
    let micros = (ticks % TICKS_PER_SECOND) * 1_000_000 / TICKS_PER_SECOND;
    format!("{}{whole}.{micros:06}", if negative { "-" } else { "" })
}

/// Build a colour bar reference picture, and hand back the file it wrote.
///
/// 🔑 **A reference with known values is the only way to judge a decode.** A frame
/// of somebody's holiday can look wrong in a way nobody can name. On a colour bar,
/// a wrong matrix shows as a green that is not the green everybody knows.
///
/// # Errors
///
/// Returns [`DecodeError`] when `ffmpeg` is missing or refuses to write.
pub fn write_colour_bars(path: &Path, width: u32, height: u32) -> Result<(), DecodeError> {
    let output = Command::new("ffmpeg")
        .current_dir(crate::probe::child_working_directory())
        .args(["-v", "error", "-nostdin", "-y"])
        .args(["-f", "lavfi", "-i"])
        .arg(format!("smptebars=size={width}x{height}:duration=1:rate=1"))
        .args(["-frames:v", "1", "-c:v", "libx264", "-pix_fmt", "yuv420p"])
        // Tag it, so the bars are the one file on the machine that does not guess.
        .args([
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_range",
            "tv",
        ])
        .arg(crate::probe::absolute(path))
        .output()
        .map_err(|source| DecodeError::FfmpegMissing { source })?;

    if output.status.success() {
        Ok(())
    } else {
        Err(DecodeError::Rejected {
            path: path.to_path_buf(),
            at: Ticks::ZERO,
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::VfrReport;
    use std::path::PathBuf;
    use vedit_core::Rational;

    fn info_with_colour(space: Option<&str>, range: Option<&str>) -> MediaInfo {
        MediaInfo {
            path: PathBuf::from("take.mp4"),
            duration: Ticks::from_secs(10),
            video_duration: Ticks::from_secs(10),
            declared_frame_rate: Rational::FPS_30,
            rotation: 0,
            average_frame_rate: Rational::FPS_30,
            width: 1920,
            height: 1080,
            pixel_format: "yuv420p".to_owned(),
            color_space: space.map(str::to_owned),
            color_range: range.map(str::to_owned),
            has_audio: false,
            sample_rate: None,
            vfr: VfrReport {
                is_vfr: false,
                median_gap: Ticks(3000),
                max_deviation: Ticks::ZERO,
                samples: 100,
            },
        }
    }

    /// 🔴 The `Done when` of TASK-0202: the two sources take different paths.
    #[test]
    fn a_bt601_limited_source_and_a_bt709_full_source_read_differently() {
        let old = interpret_colour(&info_with_colour(Some("smpte170m"), Some("tv")));
        let new = interpret_colour(&info_with_colour(Some("bt709"), Some("pc")));

        assert_eq!(old.matrix, ColourMatrix::Bt601);
        assert_eq!(old.range, ColourRange::Limited);
        assert!(old.declared, "the file said so; this is not a guess");

        assert_eq!(new.matrix, ColourMatrix::Bt709);
        assert_eq!(new.range, ColourRange::Full);
        assert!(new.declared);

        assert_ne!(old, new, "two different sources must not share one path");
        // The difference must reach ffmpeg, not stop at a Rust enum.
        assert_ne!(old.matrix.as_ffmpeg(), new.matrix.as_ffmpeg());
        assert_ne!(old.range.as_ffmpeg(), new.range.as_ffmpeg());
    }

    #[test]
    fn a_file_that_declares_nothing_is_marked_as_a_guess() {
        let guessed = interpret_colour(&info_with_colour(None, None));
        assert_eq!(guessed.matrix, ColourMatrix::Bt709);
        assert_eq!(guessed.range, ColourRange::Limited);
        assert!(
            !guessed.declared,
            "a guess that reads as a fact is how a project ships washed out"
        );
    }

    #[test]
    fn a_half_declared_file_still_counts_as_a_guess() {
        let matrix_only = interpret_colour(&info_with_colour(Some("bt709"), None));
        assert_eq!(matrix_only.matrix, ColourMatrix::Bt709);
        assert!(!matrix_only.declared, "the range was still a guess");

        let range_only = interpret_colour(&info_with_colour(None, Some("tv")));
        assert!(!range_only.declared, "the matrix was still a guess");
    }

    #[test]
    fn a_name_ffmpeg_does_not_know_falls_back_and_says_it_guessed() {
        let odd = interpret_colour(&info_with_colour(Some("nonsense"), Some("nonsense")));
        assert_eq!(odd.matrix, ColourMatrix::Bt709);
        assert_eq!(odd.range, ColourRange::Limited);
        assert!(!odd.declared);
    }

    #[test]
    fn a_position_reads_as_seconds_with_no_float_on_the_way() {
        assert_eq!(seconds_text(Ticks::ZERO), "0.000000");
        assert_eq!(seconds_text(Ticks::from_secs(3)), "3.000000");
        assert_eq!(seconds_text(Ticks(45_000)), "0.500000");
        // One frame of 29.97 is 3003 ticks, which is 33.366 milliseconds.
        assert_eq!(seconds_text(Ticks(3003)), "0.033366");
        assert_eq!(seconds_text(Ticks(-45_000)), "-0.500000");
    }

    #[test]
    fn a_frame_reports_the_bytes_it_needs() {
        assert_eq!(frame_bytes(1920, 1080), 8_294_400);
        assert_eq!(frame_bytes(1418, 754), 4_276_688);
        assert_eq!(frame_bytes(0, 0), 0);
    }
}
