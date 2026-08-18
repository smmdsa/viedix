//! What a media file IS.
//!
//! The probe reports duration, frame rate, size, colour, and whether the file
//! carries a variable frame rate. It reads; it never decides what the timeline
//! does with the answer.
//!
//! # The header lies, so we read the timestamps
//!
//! `CLAUDE.md` names VFR as a trap. Measured on 2026-08-16 against a file built
//! by dropping frames irregularly:
//!
//! | field | what the container says | the truth |
//! |---|---|---|
//! | `r_frame_rate` | `30/1` | the file has no constant rate at all |
//! | `avg_frame_rate` | `2310/181`, about 12.76 | an average of rates that vary |
//!
//! A reader that trusts `r_frame_rate` calls that file 30 fps CFR and builds a
//! timeline that drifts against it. So [`probe`] reads the packet timestamps and
//! measures the spacing itself.
//!
//! # Two facts that cost an hour if you learn them late
//!
//! 1. **Packet timestamps arrive out of order.** With B frames the first values
//!    of a plain 29.97 file are `0, 4004, 2002, 1001, 3003`. Sort before you
//!    subtract, or every file looks variable.
//! 2. **A timestamp is in the stream time base, not in seconds.** At `1/30000`
//!    one frame of 29.97 is 1001 units, which is exactly 3003 ticks.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use vedit_core::{Rational, TICKS_PER_SECOND, Ticks};

/// How many seconds of packets the VFR measurement reads.
///
/// Long enough to catch a rate that wanders, short enough that a probe of a one
/// hour file still returns at once.
const VFR_SAMPLE_SECONDS: u32 = 10;

/// A gap may sit this far from the middle gap and still count as constant.
///
/// A CFR file in a coarse time base jitters by one unit: at `1/1000`, 29.97 fps
/// alternates 33 and 34 milliseconds, which is 3 percent. Real VFR moves much
/// further than that.
const VFR_TOLERANCE_PERCENT: i64 = 25;

/// What a media file is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MediaInfo {
    /// The file, as the caller gave it.
    pub path: PathBuf,
    /// How long the WHOLE file runs, the longest stream included.
    ///
    /// 🔴 **This is the container duration, not the video one, and the two
    /// differ.** Measured on 2026-08-16 against `media/video.mp4`: the video
    /// stream runs 5.633300 s and the audio runs 5.653313 s. An import that
    /// trusted the video number would drop the last 20 milliseconds of sound,
    /// and nobody would hear what was missing until the end of a long edit.
    pub duration: Ticks,
    /// How long the picture runs. See the warning on [`MediaInfo::duration`].
    pub video_duration: Ticks,
    /// The rate the container claims. **It can lie. See [`MediaInfo::vfr`].**
    pub declared_frame_rate: Rational,
    /// The average rate the container reports.
    pub average_frame_rate: Rational,
    /// Width in pixels, **as a decode hands it back**.
    ///
    /// 🔴 **This is the DISPLAY width, not the coded one, and the difference is a
    /// silent corruption.** Measured on 2026-08-17 against `media/video-4.mp4`, a
    /// phone capture: `ffprobe` reports 1920x1080 and `ffmpeg` decodes 1080x1920,
    /// because the file carries a display matrix of -90 degrees and the decoder
    /// applies it. **The two shapes hold the same number of bytes**, so every
    /// length check passes and the picture reads with the wrong stride. See
    /// [`MediaInfo::rotation`].
    pub width: u32,
    /// Height in pixels, as a decode hands it back. See [`MediaInfo::width`].
    pub height: u32,
    /// The turn the container asks for, in degrees, clockwise.
    ///
    /// A phone held upright writes `-90`. The decoder applies it on its own, so
    /// this field is here to be REPORTED, never to be applied a second time.
    pub rotation: i32,
    /// The pixel format, such as `yuv420p`.
    pub pixel_format: String,
    /// The colour matrix, such as `bt709`. Absent when the file declares none.
    pub color_space: Option<String>,
    /// `tv` for limited range, `pc` for full. Absent when the file declares none.
    pub color_range: Option<String>,
    /// Whether the file carries sound.
    pub has_audio: bool,
    /// The sample rate of the first audio stream.
    pub sample_rate: Option<u32>,
    /// What the timestamps say about the spacing of the frames.
    pub vfr: VfrReport,
}

impl MediaInfo {
    /// The real time between two frames, MEASURED and never declared.
    ///
    /// 🔴 **`declared_frame_rate` is the field that lies.** Measured on
    /// 2026-08-17 against `media/video-4.mp4`, a phone capture: the container
    /// declares `90000/1`, which is ninety thousand frames a second. Every site
    /// that believed it computed a step of one tick, and the export of that one
    /// file cost twenty times what a constant file costs.
    ///
    /// This returns the middle gap the probe measured. When the file holds too
    /// few frames to measure, it falls back to the declared rate, and it refuses
    /// a declared rate above 1000 fps, which no camera produces.
    #[must_use]
    pub fn frame_step(&self) -> Ticks {
        if self.vfr.samples > 0 && self.vfr.median_gap.0 > 0 {
            return self.vfr.median_gap;
        }
        let declared = Ticks::from_frame(1, self.declared_frame_rate);
        // 90 ticks is one millisecond. A step under that is not a frame rate.
        if declared.0 >= 90 {
            declared
        } else {
            Ticks::from_frame(1, Rational::FPS_30)
        }
    }

    /// The rate a render grid takes when it follows this file.
    ///
    /// It is the inverse of [`MediaInfo::frame_step`], rounded to the nearest
    /// whole frame per second. `D2` uses it to pick the timebase of a project.
    #[must_use]
    pub fn measured_frame_rate(&self) -> Rational {
        let step = self.frame_step();
        if step.0 <= 0 {
            return Rational::FPS_30;
        }
        Rational::of((TICKS_PER_SECOND + step.0 / 2) / step.0, 1)
    }
}

/// What the packet timestamps say about the spacing of the frames.
///
/// 🔑 **The flag carries its evidence.** A bare boolean cannot be argued with,
/// and this one decides how the whole timeline treats the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VfrReport {
    /// Whether the spacing varies past the tolerance.
    pub is_vfr: bool,
    /// The middle gap between two frames.
    pub median_gap: Ticks,
    /// How far the worst gap sits from the middle one.
    pub max_deviation: Ticks,
    /// How many gaps the measurement read.
    pub samples: usize,
}

impl VfrReport {
    /// The report for a file with too few frames to measure.
    const fn unmeasured() -> Self {
        Self {
            is_vfr: false,
            median_gap: Ticks::ZERO,
            max_deviation: Ticks::ZERO,
            samples: 0,
        }
    }
}

/// Why a probe did not run.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    /// `ffprobe` is not on the PATH.
    #[error(
        "cannot run `ffprobe`: {source}. Install ffmpeg and put it on PATH, \
         then check it with `ffprobe -version`"
    )]
    FfprobeMissing {
        /// What the operating system reported.
        source: std::io::Error,
    },
    /// `ffprobe` ran and refused the file.
    #[error("ffprobe cannot read {path}: {message}")]
    Rejected {
        /// The file.
        path: PathBuf,
        /// What ffprobe printed on its error stream.
        message: String,
    },
    /// `ffprobe` answered with something this build cannot read.
    #[error("ffprobe returned an answer this build cannot read for {path}: {message}")]
    Unreadable {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        message: String,
    },
    /// The file holds no video stream.
    #[error("{path} carries no video stream. This build needs one")]
    NoVideoStream {
        /// The file.
        path: PathBuf,
    },
}

/// Read what a media file is.
///
/// # Errors
///
/// Returns [`ProbeError`] when `ffprobe` is missing, when it refuses the file,
/// or when the file carries no video stream.
pub fn probe(path: impl AsRef<Path>) -> Result<MediaInfo, ProbeError> {
    let path = path.as_ref();
    let streams = run_ffprobe(
        path,
        &["-print_format", "json", "-show_format", "-show_streams"],
    )?;
    let report: FfprobeOutput =
        serde_json::from_str(&streams).map_err(|e| ProbeError::Unreadable {
            path: path.to_path_buf(),
            message: format!("the stream list is not the JSON we expect: {e}"),
        })?;

    let video = report
        .streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("video"))
        .ok_or_else(|| ProbeError::NoVideoStream {
            path: path.to_path_buf(),
        })?;
    let audio = report
        .streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("audio"));

    let time_base =
        parse_rational(video.time_base.as_deref()).ok_or_else(|| ProbeError::Unreadable {
            path: path.to_path_buf(),
            message: "the video stream declares no time base".to_owned(),
        })?;

    let video_duration = video
        .duration
        .as_deref()
        .and_then(parse_seconds)
        .unwrap_or(Ticks::ZERO);
    // The container knows the longest stream. Take the widest span we can see,
    // so an import never cuts a stream it did not look at.
    let duration = report
        .format
        .as_ref()
        .and_then(|f| f.duration.as_deref())
        .and_then(parse_seconds)
        .unwrap_or(Ticks::ZERO)
        .max(video_duration);

    let vfr = measure_frame_spacing(path, time_base)?;

    // 🔴 A quarter turn swaps the shape, and NOTHING ELSE CATCHES IT. The two
    // shapes hold the same bytes, so a length check cannot tell them apart.
    let rotation = rotation_of(video);
    let display = display_size(
        video.width.unwrap_or(0),
        video.height.unwrap_or(0),
        rotation,
    );

    Ok(MediaInfo {
        path: path.to_path_buf(),
        duration,
        video_duration,
        declared_frame_rate: parse_rational(video.r_frame_rate.as_deref())
            .unwrap_or(Rational::FPS_30),
        average_frame_rate: parse_rational(video.avg_frame_rate.as_deref())
            .unwrap_or(Rational::FPS_30),
        // 🔴 The display matrix decides the shape, not the coded size.
        width: display.0,
        height: display.1,
        rotation,
        pixel_format: video
            .pix_fmt
            .clone()
            .unwrap_or_else(|| "unknown".to_owned()),
        color_space: video.color_space.clone(),
        color_range: video.color_range.clone(),
        has_audio: audio.is_some(),
        sample_rate: audio
            .and_then(|a| a.sample_rate.as_deref())
            .and_then(|s| s.parse().ok()),
        vfr,
    })
}

/// Read the packet timestamps and measure how the frames are spaced.
fn measure_frame_spacing(path: &Path, time_base: Rational) -> Result<VfrReport, ProbeError> {
    let packets = run_ffprobe(
        path,
        &[
            "-print_format",
            "json",
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=pts",
            "-read_intervals",
            &format!("%+{VFR_SAMPLE_SECONDS}"),
        ],
    )?;
    let report: FfprobePackets =
        serde_json::from_str(&packets).map_err(|e| ProbeError::Unreadable {
            path: path.to_path_buf(),
            message: format!("the packet list is not the JSON we expect: {e}"),
        })?;

    let stamps: Vec<i64> = report.packets.iter().filter_map(|p| p.pts).collect();
    Ok(analyse_timestamps(&stamps, time_base))
}

/// Decide whether a set of timestamps is evenly spaced.
///
/// This is pure on purpose. The measurement is the part that can be wrong, so it
/// must be testable with no file and no `ffprobe`.
#[must_use]
pub fn analyse_timestamps(stamps: &[i64], time_base: Rational) -> VfrReport {
    if stamps.len() < 3 {
        return VfrReport::unmeasured();
    }
    // 🔴 Sort first. B frames arrive out of order, and unsorted timestamps make
    // every file look variable.
    let mut sorted = stamps.to_vec();
    sorted.sort_unstable();

    let mut gaps: Vec<i64> = sorted.windows(2).map(|pair| pair[1] - pair[0]).collect();
    gaps.retain(|gap| *gap > 0);
    if gaps.len() < 2 {
        return VfrReport::unmeasured();
    }
    let samples = gaps.len();
    gaps.sort_unstable();
    let median = gaps[gaps.len() / 2];
    let max_deviation = gaps
        .iter()
        .map(|gap| (gap - median).abs())
        .max()
        .unwrap_or(0);

    VfrReport {
        is_vfr: max_deviation * 100 > median * VFR_TOLERANCE_PERCENT,
        median_gap: to_ticks(median, time_base),
        max_deviation: to_ticks(max_deviation, time_base),
        samples,
    }
}

/// Turn a count in the stream time base into ticks.
fn to_ticks(units: i64, time_base: Rational) -> Ticks {
    Rational::new(units.saturating_mul(time_base.num), time_base.den)
        .map_or(Ticks::ZERO, Ticks::from_seconds)
}

/// The turn a stream asks for, in whole degrees, clockwise, normalised to
/// 0, 90, 180 or 270.
///
/// `ffprobe` reports `-90` for a phone held upright, which is 270 clockwise.
fn rotation_of(video: &FfprobeStream) -> i32 {
    let raw = video
        .side_data_list
        .iter()
        .find_map(|side| side.rotation)
        .unwrap_or(0.0);
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a rotation is a small whole number of degrees"
    )]
    let degrees = raw.round() as i32;
    degrees.rem_euclid(360)
}

/// The shape a DECODE hands back, after the container's turn is applied.
///
/// 🔴 **A quarter turn swaps width and height, and the byte count does not
/// change.** 1920x1080 and 1080x1920 both hold 8294400 bytes of RGBA. Measured on
/// 2026-08-17: `media/video-4.mp4` reports 1920x1080 and decodes 1080x1920, and
/// the preview drew the picture as diagonal streaks. Every length check in this
/// build passed while it happened.
#[must_use]
fn display_size(width: u32, height: u32, rotation: i32) -> (u32, u32) {
    if matches!(rotation.rem_euclid(360), 90 | 270) {
        (height, width)
    } else {
        (width, height)
    }
}

/// Read `30000/1001` or `30` into a ratio.
fn parse_rational(text: Option<&str>) -> Option<Rational> {
    let text = text?.trim();
    let (num, den) = text.split_once('/').unwrap_or((text, "1"));
    Rational::new(num.trim().parse().ok()?, den.trim().parse().ok()?)
}

/// Read `4.004000` seconds into ticks, with no float on the way.
///
/// The text is split at the point and each half is read as an integer, so the
/// value never passes through a rounding it did not ask for.
fn parse_seconds(text: &str) -> Option<Ticks> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("n/a") {
        return None;
    }
    let (negative, text) = text.strip_prefix('-').map_or((false, text), |t| (true, t));
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let whole: i64 = whole.parse().ok()?;
    // Keep six digits of fraction: microseconds are finer than one tick.
    let digits: String = fraction
        .chars()
        .filter(char::is_ascii_digit)
        .take(6)
        .collect();
    let scale = 10_i64.pow(u32::try_from(digits.len()).ok()?);
    let fraction: i64 = if digits.is_empty() {
        0
    } else {
        digits.parse().ok()?
    };
    let total = Ticks::from_secs(whole) + Ticks::from_seconds(Rational::new(fraction, scale)?);
    Some(if negative { -total } else { total })
}

/// 🔴 Where a child process of this crate must work.
///
/// **Measured on 2026-08-16 under WSL2, three runs of each combination:**
///
/// | working directory | input file | one decode |
/// |---|---|---|
/// | `/tmp` | `/tmp` | **85 ms** |
/// | `/tmp` | `/mnt/e` | **93 ms** |
/// | `/mnt/e` | `/tmp` | 778 ms |
/// | `/mnt/e` | `/mnt/e` | 774 ms |
///
/// **The cost follows the working directory and ignores where the file lives.**
/// A child that works on the Windows drive pays nine times over, on every single
/// call. The project lives on `E:`, so without this every probe and every decode
/// would carry that toll.
///
/// The input path is made absolute before the call, because the child no longer
/// stands where the caller stands.
pub(crate) fn child_working_directory() -> std::path::PathBuf {
    std::env::temp_dir()
}

/// Make a path absolute, so it survives the change of working directory.
///
/// This does not touch the disk. A path that names nothing must stay readable in
/// the error message.
pub(crate) fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir().map_or_else(|_| path.to_path_buf(), |cwd| cwd.join(path))
}

/// Run `ffprobe` and hand back its standard output.
fn run_ffprobe(path: &Path, arguments: &[&str]) -> Result<String, ProbeError> {
    run_named_prober("ffprobe", path, arguments)
}

/// Run a named prober. The name is a parameter so a test can pass one that is
/// not there, and check that the error says what to do about it.
fn run_named_prober(program: &str, path: &Path, arguments: &[&str]) -> Result<String, ProbeError> {
    let output = Command::new(program)
        .current_dir(child_working_directory())
        .args(["-v", "error"])
        .args(arguments)
        .arg(absolute(path))
        .output()
        .map_err(|source| ProbeError::FfprobeMissing { source })?;

    if !output.status.success() {
        return Err(ProbeError::Rejected {
            path: path.to_path_buf(),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    String::from_utf8(output.stdout).map_err(|e| ProbeError::Unreadable {
        path: path.to_path_buf(),
        message: format!("ffprobe printed bytes that are not text: {e}"),
    })
}

/* ---------- the shape of what ffprobe prints ---------- */

#[derive(Deserialize)]
struct FfprobeOutput {
    #[serde(default)]
    streams: Vec<FfprobeStream>,
    format: Option<FfprobeFormat>,
}

#[derive(Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct FfprobeStream {
    codec_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    pix_fmt: Option<String>,
    r_frame_rate: Option<String>,
    avg_frame_rate: Option<String>,
    time_base: Option<String>,
    duration: Option<String>,
    color_space: Option<String>,
    color_range: Option<String>,
    sample_rate: Option<String>,
    #[serde(default)]
    side_data_list: Vec<FfprobeSideData>,
}

/// One block of side data. We read the display matrix and nothing else.
#[derive(Deserialize)]
struct FfprobeSideData {
    /// Degrees, clockwise, as ffprobe reports them. `-90` is a phone held upright.
    rotation: Option<f64>,
}

#[derive(Deserialize)]
struct FfprobePackets {
    #[serde(default)]
    packets: Vec<FfprobePacket>,
}

#[derive(Deserialize)]
struct FfprobePacket {
    pts: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 🔴 A quarter turn swaps the shape, and the byte count does not change.
    ///
    /// This is the check that the sizes alone could never make. Measured on
    /// 2026-08-17: `media/video-4.mp4` reports 1920x1080 and decodes 1080x1920.
    #[test]
    fn a_quarter_turn_swaps_the_shape_and_keeps_the_bytes() {
        for turn in [90_i32, 270, -90, -270] {
            assert_eq!(
                display_size(1920, 1080, turn.rem_euclid(360)),
                (1080, 1920),
                "{turn} degrees must swap the shape"
            );
        }
        // The trap in one line: the two shapes weigh the same.
        assert_eq!(1920 * 1080 * 4, 1080 * 1920 * 4);
    }

    #[test]
    fn a_half_turn_and_no_turn_keep_the_shape() {
        for turn in [0_i32, 180, 360, -180] {
            assert_eq!(display_size(1920, 1080, turn.rem_euclid(360)), (1920, 1080));
        }
    }

    /// The time base of a plain 29.97 file, as ffprobe reports it.
    const TB_29_97: Rational = Rational::of(1, 30_000);

    #[test]
    fn a_constant_rate_reads_as_constant() {
        // 29.97 fps at 1/30000: one frame is 1001 units.
        let stamps: Vec<i64> = (0..60).map(|n| n * 1001).collect();
        let report = analyse_timestamps(&stamps, TB_29_97);

        assert!(!report.is_vfr);
        assert_eq!(report.median_gap, Ticks(3003), "one frame of 29.97");
        assert_eq!(report.max_deviation, Ticks::ZERO);
        assert_eq!(report.samples, 59);
    }

    /// 🔴 The trap this whole module exists for.
    ///
    /// Measured on a real file on 2026-08-16: the first packets of a 29.97 file
    /// are `0, 4004, 2002, 1001, 3003, 8008, 6006, 5005, 7007`. Without the sort
    /// the gaps swing from -3003 to +4004 and a plain CFR file reads as VFR.
    #[test]
    fn timestamps_out_of_order_still_read_as_constant() {
        let stamps = [0, 4004, 2002, 1001, 3003, 8008, 6006, 5005, 7007];
        let report = analyse_timestamps(&stamps, TB_29_97);

        assert!(!report.is_vfr, "B frame order must not look like VFR");
        assert_eq!(report.median_gap, Ticks(3003));
        assert_eq!(report.max_deviation, Ticks::ZERO);
    }

    /// A coarse time base makes a constant file jitter by one millisecond.
    #[test]
    fn a_coarse_time_base_does_not_turn_a_constant_file_variable() {
        // 29.97 fps at 1/1000: the gaps alternate 33 and 34.
        let mut stamps = vec![0_i64];
        for index in 1..60 {
            let previous = stamps[index - 1];
            stamps.push(previous + if index % 3 == 0 { 34 } else { 33 });
        }
        let report = analyse_timestamps(&stamps, Rational::of(1, 1000));
        assert!(
            !report.is_vfr,
            "one millisecond of quantisation is not a variable rate"
        );
    }

    /// The numbers come from the synthetic VFR file built on 2026-08-16.
    #[test]
    fn a_variable_rate_reads_as_variable() {
        let stamps = [
            0, 1536, 3072, 3584, 4608, 6144, 7168, 7680, 9216, 10752, 12288, 13824, 14336, 18432,
        ];
        let report = analyse_timestamps(&stamps, Rational::of(1, 15_360));

        assert!(report.is_vfr, "gaps from 512 to 4096 units are variable");
        assert!(report.max_deviation > Ticks::ZERO);
        assert_eq!(report.samples, 13);
    }

    #[test]
    fn too_few_frames_report_nothing_instead_of_guessing() {
        for stamps in [vec![], vec![0], vec![0, 1001]] {
            let report = analyse_timestamps(&stamps, TB_29_97);
            assert_eq!(report.samples, 0, "a guess is worse than no answer");
            assert!(!report.is_vfr);
        }
    }

    #[test]
    fn a_ratio_reads_with_or_without_a_slash() {
        assert_eq!(
            parse_rational(Some("30000/1001")),
            Rational::new(30_000, 1001)
        );
        assert_eq!(parse_rational(Some("30")), Rational::new(30, 1));
        assert_eq!(parse_rational(Some(" 24/1 ")), Rational::new(24, 1));
        assert_eq!(parse_rational(Some("0/0")), None);
        assert_eq!(parse_rational(Some("nonsense")), None);
        assert_eq!(parse_rational(None), None);
    }

    #[test]
    fn seconds_read_into_ticks_with_no_float_on_the_way() {
        assert_eq!(parse_seconds("4.004000"), Some(Ticks(360_360)));
        assert_eq!(parse_seconds("1"), Some(Ticks(90_000)));
        assert_eq!(parse_seconds("0.5"), Some(Ticks(45_000)));
        assert_eq!(parse_seconds("-0.5"), Some(Ticks(-45_000)));
        assert_eq!(parse_seconds("N/A"), None);
        assert_eq!(parse_seconds("nonsense"), None);
    }

    /// The first thing a new machine gets wrong, so the message must say the fix.
    #[test]
    fn a_missing_ffprobe_says_what_to_install() {
        let error = run_named_prober(
            "ffprobe-that-is-not-installed",
            Path::new("take.mp4"),
            &["-show_streams"],
        )
        .expect_err("a missing program must fail");

        assert!(
            matches!(error, ProbeError::FfprobeMissing { .. }),
            "the wrong error came back: {error}"
        );
        let message = error.to_string();
        assert!(
            message.contains("Install ffmpeg"),
            "the message hides the fix"
        );
        assert!(
            message.contains("PATH"),
            "the message hides where to install it"
        );
    }

    #[test]
    fn a_time_base_turns_units_into_ticks() {
        assert_eq!(to_ticks(1001, TB_29_97), Ticks(3003));
        assert_eq!(to_ticks(1536, Rational::of(1, 15_360)), Ticks(9000));
        assert_eq!(to_ticks(0, TB_29_97), Ticks::ZERO);
    }
}
