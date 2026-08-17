//! The frame cache, against a file that really exists.
//!
//! These tests answer three questions that decide whether a scrub is usable:
//! does a run fill more than the frame that was asked for, does the memory stay
//! under its cap, and does the UI side ever block.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use vedit_core::Ticks;
use vedit_media::{
    ColourInterpretation, ColourMatrix, ColourRange, FrameCache, RUN_LENGTH, frame_bytes, probe,
};

fn fixture() -> PathBuf {
    let dir = std::env::temp_dir().join("vedit-cache-fixtures");
    std::fs::create_dir_all(&dir).expect("the fixture directory must exist");
    let path = dir.join("cache-source.mp4");
    if !path.exists() {
        let output = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args([
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x180:rate=30:duration=8",
            ])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "30"])
            .arg(&path)
            .output()
            .expect("ffmpeg must be on the PATH");
        assert!(output.status.success());
    }
    path
}

fn a_cache(byte_cap: usize) -> FrameCache {
    let info = probe(fixture()).expect("the probe must run");
    FrameCache::new(
        info,
        ColourInterpretation {
            matrix: ColourMatrix::Bt709,
            range: ColourRange::Limited,
            declared: true,
        },
        byte_cap,
    )
}

/// Wait for the worker, the way the UI does: by polling, never by blocking.
fn wait_for_frames(cache: &mut FrameCache, limit: Duration) {
    let started = Instant::now();
    while started.elapsed() < limit {
        if cache.poll() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_miss_returns_nothing_and_never_blocks() {
    let mut cache = a_cache(64 * 1024 * 1024);

    // 🔴 The measurement that matters: the UI call must be instant.
    let started = Instant::now();
    let answer = cache.frame_at(Ticks::from_secs(2));
    let elapsed = started.elapsed();

    assert!(answer.is_none(), "nothing is in memory yet");
    assert!(
        elapsed < Duration::from_millis(5),
        "frame_at took {elapsed:?}. One decode costs about 105 ms, so this call \
         must never be the thing that does it"
    );
    assert!(cache.is_busy(), "the worker must have been asked");
}

/// 🔑 The whole reason a run exists.
#[test]
fn one_request_fills_the_frames_around_it() {
    let mut cache = a_cache(64 * 1024 * 1024);
    let at = Ticks::from_secs(2);

    assert!(cache.frame_at(at).is_none());
    wait_for_frames(&mut cache, Duration::from_secs(20));

    assert!(
        cache.len() > 1,
        "a run of {RUN_LENGTH} filled only {} frame(s). The fixed cost of the \
         process is being paid once per frame again",
        cache.len()
    );
    assert!(cache.frame_at(at).is_some(), "the frame asked for is here");

    // The neighbour must be a hit, because the run covered it.
    let step = cache.tick_of(cache.index_of(at) + 1);
    assert!(
        cache.frame_at(step).is_some(),
        "the next frame missed, so a scrub pays for a whole process per frame"
    );
}

/// The cap is in bytes, and it holds.
#[test]
fn the_memory_stays_under_the_cap() {
    // Room for three frames and no more.
    let cap = frame_bytes(320, 180) * 3;
    let mut cache = a_cache(cap);
    assert_eq!(cache.capacity_in_frames(), 3);

    for second in 0..4 {
        // The answer here is not the point: some of these are hits from the run
        // before. What must hold is the memory, checked after every round.
        let _ = cache.frame_at(Ticks::from_secs(second));
        wait_for_frames(&mut cache, Duration::from_secs(20));
        assert!(
            cache.bytes() <= cap,
            "the cache holds {} bytes against a cap of {cap}",
            cache.bytes()
        );
    }
    assert!(
        cache.stats().evicted > 0,
        "a run of {RUN_LENGTH} frames into a cap of 3 must have thrown some out"
    );
    assert!(cache.len() <= 3);
}

#[test]
fn a_second_ask_for_the_same_frame_is_a_hit() {
    let mut cache = a_cache(64 * 1024 * 1024);
    let at = Ticks::from_secs(1);
    assert!(cache.frame_at(at).is_none());
    wait_for_frames(&mut cache, Duration::from_secs(20));

    let before = cache.stats().hits;
    for _ in 0..10 {
        assert!(cache.frame_at(at).is_some());
    }
    assert_eq!(
        cache.stats().hits,
        before + 10,
        "ten reads of one frame must be ten hits and no decode"
    );
}

/// Forcing another matrix makes every frame in memory wrong.
#[test]
fn changing_the_colour_empties_the_cache() {
    let mut cache = a_cache(64 * 1024 * 1024);
    assert!(cache.frame_at(Ticks::from_secs(1)).is_none());
    wait_for_frames(&mut cache, Duration::from_secs(20));
    assert!(!cache.is_empty());

    cache.set_colour(ColourInterpretation {
        matrix: ColourMatrix::Bt601,
        range: ColourRange::Limited,
        declared: true,
    });
    assert!(
        cache.is_empty(),
        "frames read through the old matrix must not survive"
    );
    assert_eq!(cache.bytes(), 0);
}

/// A drag fires a request per redraw. Only the last one may be worth decoding.
#[test]
fn a_burst_of_asks_does_not_queue_a_burst_of_decodes() {
    let mut cache = a_cache(64 * 1024 * 1024);

    let started = Instant::now();
    for step in 0..120 {
        let at = Ticks(Ticks::from_secs(6).0 * step / 120);
        let _ = cache.frame_at(at);
    }
    assert!(
        started.elapsed() < Duration::from_millis(50),
        "120 asks took {:?}. A drag makes this many in two seconds",
        started.elapsed()
    );

    wait_for_frames(&mut cache, Duration::from_secs(20));
    // Let the worker settle, then count what it actually ran.
    std::thread::sleep(Duration::from_millis(400));
    cache.poll();
    assert!(
        cache.stats().runs < 20,
        "the worker ran {} decodes for 120 asks. Stale requests are being queued \
         instead of dropped",
        cache.stats().runs
    );
}
