//! Fixtures that every media test shares.
//!
//! # 🔴 The fixture folder carries the ffmpeg version in its name
//!
//! Measured on 2026-08-17. The machine went from ffmpeg 4.4.2 to 9.0, and the
//! whole suite stayed green for twenty minutes **because the fixtures were still
//! the ones 4.4.2 had built and cached in the temporary folder.** The first
//! rebuild with 9.0 failed at once: `-vsync` is not deprecated in 9.0, it is
//! GONE.
//!
//! A cache keyed only by file name cannot tell that the tool that filled it
//! changed. **The version is in the folder name now, so a new ffmpeg builds new
//! fixtures and the flags get tested against the binary that will actually run.**

// Rust compiles this module into EVERY test binary of the crate, and each one uses
// a different part of it. Without this, whichever helper a binary happens not to
// call is reported as dead.
#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Command;

/// The folder for the fixtures of the ffmpeg on this machine.
pub fn fixture_dir(purpose: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vedit-{purpose}-{}", ffmpeg_version()));
    std::fs::create_dir_all(&dir).expect("the fixture directory must exist");
    dir
}

/// A short name for the ffmpeg that answers on this machine.
///
/// It reads the first line of `ffmpeg -version` and keeps the token after
/// `version`, with anything awkward replaced. `n9.0.1-4-gb3ef323dd2-20260817`
/// becomes exactly that, so two builds of the same release still differ.
pub fn ffmpeg_version() -> String {
    let output = Command::new("ffmpeg")
        .arg("-version")
        .output()
        .expect("ffmpeg must be on the PATH");
    let first = String::from_utf8_lossy(&output.stdout);
    let token = first
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .nth(2)
        .unwrap_or("unknown");
    token
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(40)
        .collect()
}

/// Run ffmpeg and fail loudly with what it printed.
pub fn run_ffmpeg(arguments: &[&str]) {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(arguments)
        .output()
        .expect("ffmpeg must be on the PATH. Decision D1 makes it a hard requirement");
    assert!(
        output.status.success(),
        "ffmpeg refused to build a fixture: {}\nversion: {}",
        String::from_utf8_lossy(&output.stderr),
        ffmpeg_version()
    );
}

/// A file whose frames are spaced irregularly, built by dropping frames.
///
/// 🔑 **`-fps_mode vfr`, never `-vsync vfr`.** ffmpeg 9.0 removed `-vsync`
/// outright, and 5.1 added `-fps_mode` as its name. This project standardises on
/// the 9.0 spelling on both halves, because the product runs on 9.0.
pub fn variable_rate_file(dir: &std::path::Path) -> PathBuf {
    let path = dir.join("vfr.mp4");
    if !path.exists() {
        run_ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x180:rate=30:duration=6",
            "-vf",
            "select='not(mod(n,3))+not(mod(n,7))'",
            "-fps_mode",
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
