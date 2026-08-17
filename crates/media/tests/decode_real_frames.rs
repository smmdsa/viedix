//! Decoding a frame out of a file that really exists.
//!
//! The unit tests in `decode.rs` check which colour path a file takes. **They
//! prove the choice, not that the choice reaches a pixel.** These tests decode
//! the same frame twice and count how many bytes moved.

use std::path::PathBuf;
use std::process::Command;

use vedit_core::Ticks;
use vedit_media::{
    ColourInterpretation, ColourMatrix, ColourRange, DecodeError, decode_frame, decode_frame_as,
    frame_bytes, probe,
};

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join("vedit-decode-fixtures");
    std::fs::create_dir_all(&dir).expect("the fixture directory must exist");
    dir
}

/// A moving picture with plenty of colour, and no colour tags at all.
///
/// Untagged on purpose: three of three real files on this machine are untagged,
/// so that is the case the decoder must handle well.
fn untagged_source() -> PathBuf {
    let path = scratch().join("untagged.mp4");
    if !path.exists() {
        let output = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args([
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x180:rate=30:duration=3",
            ])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&path)
            .output()
            .expect("ffmpeg must be on the PATH");
        assert!(
            output.status.success(),
            "ffmpeg refused: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    path
}

#[test]
fn a_frame_comes_back_with_the_bytes_its_size_needs() {
    let info = probe(untagged_source()).expect("the probe must run");
    let frame = decode_frame(&info, Ticks::from_secs(1)).expect("the decode must run");

    assert_eq!(frame.width, 320);
    assert_eq!(frame.height, 180);
    assert_eq!(frame.rgba.len(), frame_bytes(320, 180));
    assert_eq!(frame.rgba.len(), 320 * 180 * 4);
    assert_eq!(frame.at, Ticks::from_secs(1));
    assert!(
        !frame.colour.declared,
        "this fixture declares nothing, so the report must say it guessed"
    );
}

/// 🔴 The measurement that makes the colour choice real.
///
/// Measured by hand on 2026-08-16 against `media/video-2.mp4`: 1.513.934 of
/// 4.000.000 bytes differ between the two matrices, which is 38 percent of the
/// picture. This test repeats that on a fixture, so the difference cannot quietly
/// stop reaching `ffmpeg`.
#[test]
fn the_two_matrices_really_change_the_pixels() {
    let info = probe(untagged_source()).expect("the probe must run");
    let at = Ticks::from_secs(1);

    let as_709 = decode_frame_as(
        &info,
        at,
        ColourInterpretation {
            matrix: ColourMatrix::Bt709,
            range: ColourRange::Limited,
            declared: true,
        },
    )
    .expect("the decode must run");
    let as_601 = decode_frame_as(
        &info,
        at,
        ColourInterpretation {
            matrix: ColourMatrix::Bt601,
            range: ColourRange::Limited,
            declared: true,
        },
    )
    .expect("the decode must run");

    assert_eq!(as_709.rgba.len(), as_601.rgba.len());
    let moved = as_709
        .rgba
        .iter()
        .zip(&as_601.rgba)
        .filter(|(a, b)| a != b)
        .count();
    let percent = moved * 100 / as_709.rgba.len();

    assert!(
        percent > 10,
        "only {percent} percent of the picture moved between the two matrices. \
         The choice is not reaching ffmpeg any more"
    );
}

/// Limited and full range must not agree either.
#[test]
fn the_two_ranges_really_change_the_pixels() {
    let info = probe(untagged_source()).expect("the probe must run");
    let at = Ticks::from_secs(1);
    let base = ColourInterpretation {
        matrix: ColourMatrix::Bt709,
        range: ColourRange::Limited,
        declared: true,
    };

    let limited = decode_frame_as(&info, at, base).expect("the decode must run");
    let full = decode_frame_as(
        &info,
        at,
        ColourInterpretation {
            range: ColourRange::Full,
            ..base
        },
    )
    .expect("the decode must run");

    assert_ne!(
        limited.rgba, full.rgba,
        "reading limited as full must change the picture, or black is not black"
    );
}

/// Two positions in a moving picture must not return the same frame.
#[test]
fn two_positions_return_two_different_pictures() {
    let info = probe(untagged_source()).expect("the probe must run");
    let first = decode_frame(&info, Ticks::ZERO).expect("the decode must run");
    let later = decode_frame(&info, Ticks::from_secs(2)).expect("the decode must run");

    assert_ne!(
        first.rgba, later.rgba,
        "the seek did not move, so every preview would show frame zero"
    );
}

#[test]
fn a_seek_past_the_end_reports_what_it_got() {
    let info = probe(untagged_source()).expect("the probe must run");
    let error = decode_frame(&info, Ticks::from_secs(600))
        .expect_err("a seek past the end must not return a picture");

    match error {
        DecodeError::WrongSize { expected, got, .. } => {
            assert_eq!(expected, 320 * 180 * 4);
            assert_ne!(got, expected);
        }
        other => panic!("the wrong error came back: {other}"),
    }
}
