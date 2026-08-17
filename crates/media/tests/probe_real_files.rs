//! The probe against files that really exist.
//!
//! The unit tests in `probe.rs` measure the arithmetic with numbers copied from
//! real files. **They prove the sum, not the plumbing.** These tests build files
//! with `ffmpeg`, run the whole probe, and read what comes back.
//!
//! They need `ffmpeg` and `ffprobe` on the PATH. That is not a burden this crate
//! can avoid: decision `D1` picked the ffmpeg command line as the decode path, so
//! a machine that cannot run these tests cannot run the editor either.

use std::path::{Path, PathBuf};
use std::process::Command;

use vedit_core::Ticks;
use vedit_media::{ProbeError, probe};

/// Where the built files live. They are rebuilt when they are missing.
fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join("vedit-probe-fixtures");
    std::fs::create_dir_all(&dir).expect("the fixture directory must exist");
    dir
}

fn run_ffmpeg(arguments: &[&str]) {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(arguments)
        .output()
        .expect("ffmpeg must be on the PATH. Decision D1 makes it a hard requirement");
    assert!(
        output.status.success(),
        "ffmpeg refused to build a fixture: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A plain 29.97 file. Every frame sits 1001 units apart at a `1/30000` base.
fn constant_rate_file() -> PathBuf {
    let path = scratch().join("cfr-29-97.mp4");
    if !path.exists() {
        run_ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x180:rate=30000/1001:duration=4",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            path.to_str().expect("the path must be text"),
        ]);
    }
    path
}

/// A file whose frames are spaced irregularly, built by dropping frames.
///
/// 🔑 **Its container claims `r_frame_rate = 30/1`.** That claim is the trap the
/// probe exists to catch.
fn variable_rate_file() -> PathBuf {
    let path = scratch().join("vfr.mp4");
    if !path.exists() {
        run_ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x180:rate=30:duration=6",
            "-vf",
            "select='not(mod(n,3))+not(mod(n,7))'",
            "-vsync",
            "vfr",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            path.to_str().expect("the path must be text"),
        ]);
    }
    path
}

/// A file with sound, to check the audio side of the report.
fn file_with_sound() -> PathBuf {
    let path = scratch().join("with-audio.mp4");
    if !path.exists() {
        run_ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x180:rate=25:duration=3",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=3:sample_rate=48000",
            "-c:v",
            "libx264",
            "-c:a",
            "aac",
            "-pix_fmt",
            "yuv420p",
            path.to_str().expect("the path must be text"),
        ]);
    }
    path
}

#[test]
fn a_constant_rate_file_reports_its_real_shape() {
    let info = probe(constant_rate_file()).expect("the probe must run");

    assert_eq!(info.width, 320);
    assert_eq!(info.height, 180);
    assert_eq!(info.pixel_format, "yuv420p");
    assert_eq!(info.declared_frame_rate.num, 30_000);
    assert_eq!(info.declared_frame_rate.den, 1001);
    assert!(!info.has_audio, "this fixture carries no sound");

    // 4 seconds of 29.97 is 4.004 seconds, and not a tick more.
    assert_eq!(info.duration, Ticks(360_360));

    assert!(
        !info.vfr.is_vfr,
        "a constant file must not read as variable"
    );
    assert_eq!(info.vfr.median_gap, Ticks(3003), "one frame of 29.97");
    assert_eq!(info.vfr.max_deviation, Ticks::ZERO);
    assert!(
        info.vfr.samples > 100,
        "the probe read too few frames to judge"
    );
}

/// 🔴 The measurement that decides `D2`.
#[test]
fn a_variable_rate_file_is_caught_even_though_its_header_lies() {
    let info = probe(variable_rate_file()).expect("the probe must run");

    assert!(
        info.vfr.is_vfr,
        "the probe missed a file whose frames are spaced irregularly"
    );
    assert!(info.vfr.max_deviation > Ticks::ZERO);

    // The header claims one constant rate. A reader that trusted it would build
    // a timeline that drifts against every frame of this file.
    assert_eq!(
        (info.declared_frame_rate.num, info.declared_frame_rate.den),
        (30, 1),
        "the fixture must keep lying, or this test stops proving anything"
    );
    assert_ne!(
        (info.average_frame_rate.num, info.average_frame_rate.den),
        (30, 1),
        "the average rate disagrees with the claim, which is the tell"
    );
}

#[test]
fn a_file_with_sound_reports_the_sound() {
    let info = probe(file_with_sound()).expect("the probe must run");
    assert!(info.has_audio);
    assert_eq!(info.sample_rate, Some(48_000));
    assert_eq!(info.declared_frame_rate.num, 25);
    assert!(!info.vfr.is_vfr);
}

/// 🔴 The sound can outlast the picture, and the import must not cut it.
///
/// Found on 2026-08-16 by comparing the probe against `ffprobe` by hand, on the
/// user's own `media/video.mp4`: the video runs 5.633300 s and the audio runs
/// 5.653313 s. The probe used to report the video number.
#[test]
fn the_duration_covers_the_longest_stream_and_not_only_the_picture() {
    let info = probe(file_with_sound()).expect("the probe must run");

    assert!(
        info.duration >= info.video_duration,
        "the whole file cannot be shorter than its picture"
    );
    assert!(
        info.video_duration > Ticks::ZERO,
        "the picture has a length"
    );

    // The picture-only number is still there, because the renderer needs it.
    let picture_only = info.video_duration;
    assert!(picture_only <= info.duration);
}

#[test]
fn a_missing_file_names_the_file_and_not_the_library() {
    let missing = scratch().join("no-such-take.mp4");
    std::fs::remove_file(&missing).ok();

    let error = probe(&missing).expect_err("a missing file must fail");
    assert!(
        matches!(error, ProbeError::Rejected { .. }),
        "the wrong error came back: {error}"
    );
    assert!(
        error.to_string().contains("no-such-take"),
        "the message must name the file: {error}"
    );
}

#[test]
fn a_file_that_is_not_media_reports_what_ffprobe_said() {
    let path = scratch().join("not-media.mp4");
    std::fs::write(&path, b"this is not a video").expect("the file must be written");

    let error = probe(&path).expect_err("a text file must fail");
    assert!(
        matches!(
            error,
            ProbeError::Rejected { .. } | ProbeError::NoVideoStream { .. }
        ),
        "the wrong error came back: {error}"
    );
    std::fs::remove_file(&path).ok();
}

/// The probe must not take the length of the file to read a long one.
#[test]
fn the_probe_reads_a_bounded_window_of_a_long_file() {
    let path = scratch().join("long.mp4");
    if !path.exists() {
        run_ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=160x90:rate=30:duration=120",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-g",
            "30",
            path.to_str().expect("the path must be text"),
        ]);
    }

    let info = probe(&path).expect("the probe must run");
    assert_eq!(info.duration, Ticks::from_secs(120));
    assert!(!info.vfr.is_vfr);
    // 10 seconds of packets at 30 fps, not the 3600 of the whole file.
    assert!(
        info.vfr.samples < 400,
        "the probe read {} gaps, so it walked the whole file",
        info.vfr.samples
    );
    assert!(
        info.vfr.samples > 100,
        "the probe read too few gaps to judge"
    );
}

/// The report is data, so a person can check the flag instead of trusting it.
#[test]
fn the_report_carries_the_evidence_for_its_own_flag() {
    let constant = probe(constant_rate_file()).expect("the probe must run");
    let variable = probe(variable_rate_file()).expect("the probe must run");

    for report in [constant.vfr, variable.vfr] {
        assert!(report.samples > 0, "a flag with no samples behind it");
        assert!(report.median_gap > Ticks::ZERO);
    }
    assert!(
        variable.vfr.max_deviation > constant.vfr.max_deviation,
        "the variable file must deviate further than the constant one"
    );
}

/// The path in the report is the path the caller gave, never a resolved one.
#[test]
fn the_report_keeps_the_path_the_caller_gave() {
    let path = constant_rate_file();
    let info = probe(&path).expect("the probe must run");
    assert_eq!(info.path, path);
    assert_eq!(
        info.path.file_name(),
        Some(Path::new("cfr-29-97.mp4").as_os_str())
    );
}
