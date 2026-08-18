//! The export, measured against the file it wrote.
//!
//! # 🔴 These carry `#[ignore]`, and here is why
//!
//! Run them with the WINDOWS toolchain:
//!
//! ```bash
//! /mnt/c/Users/mrtia/.cargo/bin/cargo.exe test -p vedit-render \
//!     --target-dir target-windows --test export_a_file -- --ignored --nocapture
//! ```
//!
//! Measured on 2026-08-17: under WSL2 the Vulkan stack HANGS after a run of
//! device creations. It does not fail, so a hung test stops every other test in
//! the workspace. The rule is the same one `two_canvases.rs` states, and it
//! follows decision `D4`: develop in WSL, run on Windows.
//!
//! # What a green here does and does not say
//!
//! It says the file exists, holds the frames the timeline holds, carries the size
//! that was asked for, and declares BT.709 limited. **It does not say the picture
//! is right.** No test in this repo can see a frame. `TASK-0302` closes on a
//! person opening the file in a player.

use std::path::PathBuf;

use vedit_core::{Aspect, Cmd, Document, Rational, Ticks, TrackKind};
use vedit_render::{
    Compositor, Encoder, ExportSettings, export_document, frame_count, output_name, preset_for,
};

/// How long the exported test file runs.
const SECONDS: i64 = 2;

fn compositor() -> Option<Compositor> {
    match Compositor::new() {
        Ok(compositor) => {
            println!("GPU: {}", compositor.adapter());
            Some(compositor)
        }
        Err(error) => {
            println!("no GPU on this machine, skipping: {error}");
            None
        }
    }
}

/// A source file to cut, of a named length.
///
/// 🔴 **Every test writes its OWN file, and the length is a parameter.** The
/// first version shared one path and called `write_colour_bars`, which writes a
/// single frame at 1 fps. Two faults came out of that in one run: the tests raced
/// each other on the same path, and a 2 s clip over a 1 frame source reported 44
/// black frames. `testsrc` prints a frame counter, so a repeated frame shows.
///
/// 🔴 **The prefix is `vedit-source-` and the exports are `vedit-export-`.** The
/// second version named both halves the same and each test wrote its export over
/// its own source. `ffmpeg` truncates an output before it reads anything, so the
/// decode came back with `moov atom not found` and named the source, not the
/// collision.
fn a_source(name: &str, seconds: i64) -> Option<PathBuf> {
    let path = std::env::temp_dir().join(format!("vedit-source-{name}.mp4"));
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc=size=640x360:rate=30:duration={seconds}"))
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .args(["-colorspace", "bt709", "-color_range", "tv"])
        .arg(&path)
        .output();
    match made {
        Ok(output) if output.status.success() => Some(path),
        Ok(output) => {
            println!(
                "cannot build the source, skipping: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
            None
        }
        Err(error) => {
            println!("cannot run ffmpeg, skipping: {error}");
            None
        }
    }
}

/// A one clip timeline over that source, built through the command bus.
fn a_project(source: PathBuf) -> Document {
    let mut document = Document::new(Rational::FPS_30);
    document
        .apply(Cmd::AddTrack {
            name: "V1".to_owned(),
            kind: TrackKind::Video,
        })
        .expect("the track must go in");
    let track = document.tracks()[0].id();
    document
        .apply(Cmd::AddClip {
            track,
            source,
            at: Ticks::ZERO,
            source_in: Ticks::ZERO,
            source_out: Ticks::from_secs(SECONDS),
        })
        .expect("the clip must go in");
    document
}

/// Ask `ffprobe` one field of the video stream.
fn field_of(path: &std::path::Path, entry: &str) -> String {
    one_field(path, "v:0", entry)
}

/// Ask `ffprobe` one field of one stream. An absent stream answers empty.
fn one_field(path: &std::path::Path, stream: &str, entry: &str) -> String {
    let output = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", stream])
        .args(["-count_frames", "-show_entries", entry])
        .args(["-of", "default=noprint_wrappers=1:nokey=1"])
        .arg(path)
        .output()
        .expect("ffprobe must run. Put ffmpeg on PATH");
    assert!(
        output.status.success(),
        "ffprobe refused {}: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// 🔴 The `Done when` of TASK-0302, the half a machine can check.
///
/// The frame count of the file must equal the frame count the timeline says. A
/// short write costs no error: `ffmpeg` takes what it gets and writes a short
/// file. Only these two numbers catch it.
#[test]
#[ignore = "needs a GPU and ffmpeg. Run with the Windows toolchain: see the module note"]
fn the_file_holds_the_frames_the_timeline_holds() {
    let Some(compositor) = compositor() else {
        return;
    };
    let Some(source) = a_source("count", SECONDS) else {
        return;
    };
    let document = a_project(source);
    let output = std::env::temp_dir().join("vedit-export-16x9.mp4");
    let settings = ExportSettings::new(
        &document,
        Aspect::Landscape,
        Encoder::preferred(),
        output.clone(),
    );
    println!("encoder: {}", settings.encoder);

    let report = export_document(&document, &compositor, &settings, |_, _| {})
        .expect("the export must write a file");

    let expected = frame_count(document.duration(), settings.fps);
    assert_eq!(expected, SECONDS as u64 * 30, "the timeline must hold 2 s");
    assert_eq!(report.frames, expected, "the export must write every frame");
    assert_eq!(
        report.black_frames, 0,
        "every frame must carry a picture. {} of {} came back black",
        report.black_frames, report.frames
    );

    let read = field_of(&output, "stream=nb_read_frames");
    assert_eq!(
        read,
        expected.to_string(),
        "the file holds {read} frame(s) and the timeline holds {expected}"
    );
}

/// The size and the colour tags, read back off the file.
///
/// 🔑 **This is the check the eye cannot make.** A wrong matrix looks like a
/// colour a person cannot name, and nobody can name it against footage they have
/// never seen graded right. The tag is a number, so a machine reads it.
#[test]
#[ignore = "needs a GPU and ffmpeg. Run with the Windows toolchain: see the module note"]
fn the_file_declares_the_size_and_the_colour_it_was_told_to() {
    let Some(compositor) = compositor() else {
        return;
    };
    let Some(source) = a_source("tags", SECONDS) else {
        return;
    };
    let document = a_project(source);
    let output = std::env::temp_dir().join("vedit-export-tags.mp4");
    let settings = ExportSettings::new(
        &document,
        Aspect::Landscape,
        Encoder::preferred(),
        output.clone(),
    )
    .limited_to(Ticks::from_secs(1));

    export_document(&document, &compositor, &settings, |_, _| {})
        .expect("the export must write a file");

    let (width, height) = preset_for(Aspect::Landscape);
    assert_eq!(field_of(&output, "stream=width"), width.to_string());
    assert_eq!(field_of(&output, "stream=height"), height.to_string());
    assert_eq!(field_of(&output, "stream=color_space"), "bt709");
    assert_eq!(field_of(&output, "stream=color_primaries"), "bt709");
    assert_eq!(field_of(&output, "stream=color_transfer"), "bt709");
    assert_eq!(field_of(&output, "stream=color_range"), "tv");
    assert_eq!(field_of(&output, "stream=pix_fmt"), "yuv420p");
}

/// `--seconds` must cut the export short and write exactly that much.
#[test]
#[ignore = "needs a GPU and ffmpeg. Run with the Windows toolchain: see the module note"]
fn a_limit_writes_exactly_the_seconds_it_names() {
    let Some(compositor) = compositor() else {
        return;
    };
    let Some(source) = a_source("short", SECONDS) else {
        return;
    };
    let document = a_project(source);
    let output = std::env::temp_dir().join("vedit-export-short.mp4");
    let settings = ExportSettings::new(
        &document,
        Aspect::Landscape,
        Encoder::preferred(),
        output.clone(),
    )
    .limited_to(Ticks::from_secs(1));

    let report = export_document(&document, &compositor, &settings, |_, _| {})
        .expect("the export must write a file");

    assert_eq!(report.frames, 30, "one second at 30 fps is 30 frames");
    assert_eq!(field_of(&output, "stream=nb_read_frames"), "30");
}

/// A source of one flat colour, so a machine can tell two clips apart.
fn a_colour_source(name: &str, colour: &str, seconds: i64) -> Option<PathBuf> {
    let path = std::env::temp_dir().join(format!("vedit-source-{name}.mp4"));
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i"])
        .arg(format!(
            "color={colour}:size=640x360:rate=30:duration={seconds}"
        ))
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .args(["-colorspace", "bt709", "-color_range", "tv"])
        .arg(&path)
        .output();
    match made {
        Ok(output) if output.status.success() => Some(path),
        _ => {
            println!("cannot build the {colour} source, skipping");
            None
        }
    }
}

/// The first frame of an exported file whose centre pixel is more green than red.
///
/// It decodes with our own decoder, so the colour is read the way the rest of
/// the build reads it. A flat red and a flat lime survive any matrix: the test
/// asks which channel is larger, never for an exact value.
fn first_green_frame(path: &std::path::Path, count: u32) -> Option<usize> {
    let info = vedit_media::probe(path).ok()?;
    let colour = vedit_media::interpret_colour(&info);
    // Read on the same grid the export wrote.
    let frames =
        vedit_media::decode_run(&info, Ticks::ZERO, count, colour, Rational::FPS_30).ok()?;
    frames.iter().position(|frame| {
        let middle =
            (frame.height as usize / 2 * frame.width as usize + frame.width as usize / 2) * 4;
        frame
            .rgba
            .get(middle..middle + 3)
            .is_some_and(|pixel| pixel[1] > pixel[0])
    })
}

/// 🔴 The `Done when` of TASK-0303: the cut lands on the same frame in both.
///
/// **This is the promise of the whole sprint, and it is the one half a machine
/// can hold.** One project, two canvases, and the edit must not move. A build
/// that re-read the document per aspect would pass every other test here and
/// fail this one by a frame or two, which is exactly the error nobody sees until
/// the files sit side by side.
#[test]
#[ignore = "needs a GPU and ffmpeg. Run with the Windows toolchain: see the module note"]
fn the_cut_lands_on_the_same_frame_in_both_aspects() {
    let Some(compositor) = compositor() else {
        return;
    };
    let (Some(red), Some(green)) = (
        a_colour_source("red", "red", 1),
        a_colour_source("green", "lime", 1),
    ) else {
        return;
    };

    // One project: red for a second, then green. The cut sits on frame 30.
    let mut document = Document::new(Rational::FPS_30);
    document
        .apply(Cmd::AddTrack {
            name: "V1".to_owned(),
            kind: TrackKind::Video,
        })
        .expect("the track must go in");
    let track = document.tracks()[0].id();
    for (index, source) in [red, green].into_iter().enumerate() {
        document
            .apply(Cmd::AddClip {
                track,
                source,
                at: Ticks::from_secs(index as i64),
                source_in: Ticks::ZERO,
                source_out: Ticks::from_secs(1),
            })
            .expect("the clip must go in");
    }
    assert_eq!(frame_count(document.duration(), Rational::FPS_30), 60);

    let base = std::env::temp_dir().join("vedit-both.mp4");
    let encoder = Encoder::preferred();
    let mut cuts = Vec::new();

    // 🔴 `document` is read here and never written. Two files, no edit between.
    for aspect in Aspect::ALL {
        let output = output_name(&base, aspect);
        let settings = ExportSettings::new(&document, aspect, encoder, output.clone());
        let report = export_document(&document, &compositor, &settings, |_, _| {})
            .expect("both aspects must export");
        assert_eq!(report.frames, 60, "{aspect:?} lost a frame");
        assert_eq!(report.black_frames, 0, "{aspect:?} drew black");
        assert_eq!(
            (settings.size.0, settings.size.1),
            preset_for(aspect),
            "{aspect:?} took the wrong preset"
        );
        cuts.push((
            aspect,
            first_green_frame(&output, 60).expect("the second clip must show"),
        ));
    }

    assert_eq!(cuts.len(), 2, "the sprint promises TWO files");
    assert_eq!(
        cuts[0].1, cuts[1].1,
        "the cut moved between the aspects: {cuts:?}"
    );
    assert_eq!(
        cuts[0].1, 30,
        "the cut must sit on frame 30, and it sits on {}",
        cuts[0].1
    );
}

/// A source that carries picture AND sound.
fn a_noisy_source(name: &str, hz: u32, seconds: i64) -> Option<PathBuf> {
    let path = std::env::temp_dir().join(format!("vedit-source-{name}.mp4"));
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y"])
        .args(["-f", "lavfi", "-i"])
        .arg(format!("testsrc=size=640x360:rate=30:duration={seconds}"))
        .args(["-f", "lavfi", "-i"])
        .arg(format!(
            "sine=frequency={hz}:sample_rate=44100:duration={seconds}"
        ))
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .args(["-colorspace", "bt709", "-color_range", "tv"])
        // 44.1 kHz on purpose: the export writes 48 kHz, so the resample runs.
        .args(["-c:a", "aac", "-ar", "44100"])
        .arg(&path)
        .output();
    match made {
        Ok(output) if output.status.success() => Some(path),
        _ => {
            println!("cannot build the noisy source, skipping");
            None
        }
    }
}

/// 🔴 The `Done when` of TASK-0304, the half a machine can check.
///
/// **No test in this repo can hear.** This one checks that the sound is there,
/// that it lasts what the picture lasts, and that the picture was not encoded a
/// second time. The sync itself is the user's ear, on a clip with speech, and
/// the task says so.
#[test]
#[ignore = "needs a GPU and ffmpeg. Run with the Windows toolchain: see the module note"]
fn the_file_carries_sound_that_lasts_what_the_picture_lasts() {
    let Some(compositor) = compositor() else {
        return;
    };
    let Some(source) = a_noisy_source("noisy", 440, SECONDS) else {
        return;
    };
    let document = a_project(source);
    let output = std::env::temp_dir().join("vedit-export-sound.mp4");
    let settings = ExportSettings::new(
        &document,
        Aspect::Landscape,
        Encoder::preferred(),
        output.clone(),
    );

    let report = export_document(&document, &compositor, &settings, |_, _| {})
        .expect("the export must write a file");

    let sound = report.sound.expect("the timeline carries sound");
    assert_eq!(sound.rate, 48_000, "the export rate is fixed at 48 kHz");
    assert_eq!(sound.spans, 1);
    assert_eq!(sound.silent_sources, 0);
    assert_eq!(
        sound.duration,
        document.duration(),
        "the sound must last the whole timeline"
    );

    // The file itself, read back.
    assert_eq!(field_of(&output, "stream=nb_read_frames"), "60");
    let codec = one_field(&output, "a:0", "stream=codec_name");
    assert_eq!(codec, "aac", "the file must carry an audio stream");
    assert_eq!(one_field(&output, "a:0", "stream=sample_rate"), "48000");

    // 🔴 The picture must not have been encoded twice. `-c:v copy` keeps the
    // pixel format and the colour tags the first pass wrote.
    assert_eq!(field_of(&output, "stream=color_space"), "bt709");
    assert_eq!(field_of(&output, "stream=pix_fmt"), "yuv420p");

    // No side files left behind.
    for leftover in [
        "vedit-export-sound.silent.mp4",
        "vedit-export-sound.silent.wav",
    ] {
        let path = std::env::temp_dir().join(leftover);
        assert!(!path.exists(), "{} was left behind", path.display());
    }
}

/// A timeline of silent sources writes a silent file, and says so.
///
/// 🔑 **Silence is not an error.** A project of screen captures with no
/// microphone is a real project, and the export must not stop for it.
#[test]
#[ignore = "needs a GPU and ffmpeg. Run with the Windows toolchain: see the module note"]
fn a_timeline_with_no_sound_writes_a_silent_file_and_says_so() {
    let Some(compositor) = compositor() else {
        return;
    };
    // `a_source` writes picture only.
    let Some(source) = a_source("mute", SECONDS) else {
        return;
    };
    let document = a_project(source);
    let output = std::env::temp_dir().join("vedit-export-mute.mp4");
    let settings = ExportSettings::new(
        &document,
        Aspect::Landscape,
        Encoder::preferred(),
        output.clone(),
    );

    let report = export_document(&document, &compositor, &settings, |_, _| {})
        .expect("a silent timeline must still export");

    assert!(report.sound.is_none(), "there was no sound to report");
    assert_eq!(report.frames, 60);
    assert_eq!(field_of(&output, "stream=nb_read_frames"), "60");
    assert!(
        one_field(&output, "a:0", "stream=codec_name").is_empty(),
        "a silent timeline must not gain an audio stream"
    );
}

/// 🔴 A clip that outruns its source writes black, and writes every frame.
///
/// The export does not stop and does not fail. It cannot: a timeline of ten
/// clips must not lose the ninth because the second one is short. So the count
/// stays whole and `black_frames` carries the news.
///
/// This test exists because the first run of this file reported 44 black frames
/// and the export was right. **A number nobody prints is a fault nobody sees.**
#[test]
#[ignore = "needs a GPU and ffmpeg. Run with the Windows toolchain: see the module note"]
fn a_clip_longer_than_its_source_writes_black_and_says_so() {
    let Some(compositor) = compositor() else {
        return;
    };
    // One second of source under a two second clip.
    let Some(source) = a_source("stub", 1) else {
        return;
    };
    let document = a_project(source);
    let output = std::env::temp_dir().join("vedit-export-stub.mp4");
    let settings = ExportSettings::new(
        &document,
        Aspect::Landscape,
        Encoder::preferred(),
        output.clone(),
    );

    let report = export_document(&document, &compositor, &settings, |_, _| {})
        .expect("a short source must not stop the export");

    assert_eq!(
        report.frames, 60,
        "every frame of the timeline still goes in"
    );
    assert_eq!(field_of(&output, "stream=nb_read_frames"), "60");
    assert!(
        report.black_frames >= 25 && report.black_frames <= 35,
        "about half the export must be black, and it reported {}",
        report.black_frames
    );
}
