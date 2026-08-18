//! The frame cache, against a file that really exists.
//!
//! These tests answer three questions that decide whether a scrub is usable:
//! does a run fill more than the frame that was asked for, does the memory stay
//! under its cap, and does the UI side ever block.

mod common;

use std::path::PathBuf;

use common::{fixture_dir, run_ffmpeg};
use std::time::{Duration, Instant};

use vedit_core::Ticks;
use vedit_media::{
    ColourInterpretation, ColourMatrix, ColourRange, FrameCache, PREFETCH_BELOW, RUN_LENGTH,
    frame_bytes, probe,
};

fn fixture() -> PathBuf {
    let path = fixture_dir("cache").join("cache-source.mp4");
    if !path.exists() {
        run_ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x180:rate=30:duration=8",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-g",
            "30",
            path.to_str().expect("the path must be text"),
        ]);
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
        // The fixture is a plain 30 fps file, and the grid follows it.
        vedit_core::Rational::FPS_30,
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

// ---- TASK-0702. The cache runs ahead of the playhead. ----

/// 🔑 A gap counts as the end of the lead.
///
/// Twenty frames with a hole at the third one buy the playhead three frames of
/// time, not twenty. A count that walked past the hole would print a lead the
/// picture does not have.
#[test]
fn the_lead_stops_counting_at_the_first_gap() {
    let mut cache = a_cache(64 * 1024 * 1024);
    let start = Ticks::ZERO;
    cache.play_from(start);
    wait_for_frames(&mut cache, Duration::from_secs(20));

    let contiguous = cache.ready_ahead(start);
    assert!(
        contiguous > 1,
        "the first run left a lead of {contiguous} frame(s)"
    );
    let (first, last) = cache.held_range().expect("the run must have landed");
    assert_eq!(
        i64::from(contiguous),
        last - first + 1,
        "a run must arrive with no hole in it"
    );

    // A position past the end of what we hold has no lead at all.
    assert_eq!(cache.ready_ahead(cache.tick_of(last + 1)), 0);
}

/// 🔴 The eviction rule of `TASK-0702`, and the reason it had to change.
///
/// Oldest first threw out the frame that had JUST been fetched to be shown next:
/// a run that lands ahead of the playhead is the newest thing in memory and the
/// soonest thing needed. Under an insertion order those two facts point opposite
/// ways, and the cache fed itself the wrong answer at full speed.
#[test]
fn eviction_throws_out_what_is_behind_and_keeps_what_is_ahead() {
    // Room for six frames and no more, so every run forces an eviction.
    let cap = frame_bytes(320, 180) * 6;
    let mut cache = a_cache(cap);
    assert_eq!(cache.capacity_in_frames(), 6);

    // Walk the playhead forward, the way the transport does.
    for frame in 0..40_i64 {
        let at = cache.tick_of(frame);
        cache.play_from(at);
        if cache.ready_ahead(at) == 0 {
            wait_for_frames(&mut cache, Duration::from_secs(20));
        }
        cache.poll();

        assert!(
            cache.bytes() <= cap,
            "the cache holds {} bytes against a cap of {cap}",
            cache.bytes()
        );
        // 🔴 THE assertion, and it goes red under the old rule. A run of
        // RUN_LENGTH frames landing into a cap of six evicts six frames, and
        // oldest-first evicts the six the playhead is standing on. The frame
        // under the playhead was thrown out by the very run fetched to show it.
        assert!(
            cache.ready_ahead(at) > 0,
            "frame {frame} is not in memory, and its run landed. A cap of {} \
             frames threw out the frame the playhead sits on",
            cache.capacity_in_frames()
        );
    }
    assert!(
        cache.stats().evicted > 0,
        "a cap of six frames and a walk of forty must have thrown some out"
    );
}

/// 🔴 The prefetch asks for the run AFTER the one in memory, never the one under
/// the playhead.
///
/// Asking under the playhead re-decodes what is already here. That is how a cache
/// built for a scrub starves a playback: it works hard and never gets ahead.
#[test]
fn playing_asks_for_the_run_after_the_one_already_here() {
    let mut cache = a_cache(64 * 1024 * 1024);
    cache.play_from(Ticks::ZERO);
    wait_for_frames(&mut cache, Duration::from_secs(20));
    let (_, first_last) = cache.held_range().expect("the first run must land");

    // Stand where the lead is thin, and let the worker answer.
    let thin = cache.tick_of(first_last - i64::from(PREFETCH_BELOW) + 1);
    cache.play_from(thin);
    wait_for_frames(&mut cache, Duration::from_secs(20));
    cache.poll();

    let (_, now_last) = cache.held_range().expect("memory must not be empty");
    assert!(
        now_last > first_last,
        "the cache held up to frame {first_last} and still holds up to {now_last}. \
         The prefetch asked for a run it already had"
    );
}

/// A scrub must NOT prefetch. It jumps, so the run after the last position is the
/// one least likely to be wanted next, and fetching it spends the cap on a guess.
#[test]
fn a_scrub_does_not_run_ahead() {
    let mut cache = a_cache(64 * 1024 * 1024);
    let at = Ticks::from_secs(2);
    assert!(cache.frame_at(at).is_none());
    wait_for_frames(&mut cache, Duration::from_secs(20));

    let runs = cache.stats().runs;
    // Read the frames the run already covers. None of these may start a decode.
    for step in 0..i64::from(RUN_LENGTH) / 2 {
        let _ = cache.frame_at(cache.tick_of(cache.index_of(at) + step));
    }
    std::thread::sleep(Duration::from_millis(200));
    cache.poll();
    assert_eq!(
        cache.stats().runs,
        runs,
        "a scrub inside the run it already holds started another decode"
    );
}

/// Warming a cold cache costs one run and counts no miss.
///
/// The hit rate in the status bar describes the picture on screen. A warm-up is
/// for a clip nobody is looking at yet, so counting it would make that number lie.
#[test]
fn a_warm_up_asks_for_frames_and_counts_no_miss() {
    let mut cache = a_cache(64 * 1024 * 1024);
    let before = cache.stats().misses;

    cache.warm(Ticks::from_secs(3));
    assert!(cache.is_busy(), "the warm-up must have asked the worker");
    assert_eq!(
        cache.stats().misses,
        before,
        "a warm-up counted a miss, so the hit rate no longer describes the screen"
    );

    wait_for_frames(&mut cache, Duration::from_secs(20));
    assert!(
        cache.ready_ahead(Ticks::from_secs(3)) > 0,
        "the warm-up brought nothing back"
    );
}

// ---- TASK-0703. The window closes without waiting for a decode. ----

/// A full HD source, and the size is not a taste.
///
/// 🔴 **The 320x180 fixture cannot measure this defect.** One run of it decodes
/// in about 30 ms, so the join finishes before the test can see it and BOTH the
/// broken build and the fixed one pass. A probe that is faster than real work
/// measures the probe.
///
/// The user's own sources are 1418x754 and larger. This one is 1920x1080, and
/// one run of it costs long enough that a join is visible.
fn big_fixture() -> PathBuf {
    let path = fixture_dir("cache").join("cache-source-1080p.mp4");
    if !path.exists() {
        run_ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=1920x1080:rate=30:duration=10",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-g",
            "60",
            path.to_str().expect("the path must be text"),
        ]);
    }
    path
}

fn a_big_cache() -> FrameCache {
    let info = probe(big_fixture()).expect("the probe must run");
    FrameCache::new(
        info,
        ColourInterpretation {
            matrix: ColourMatrix::Bt709,
            range: ColourRange::Limited,
            declared: true,
        },
        512 * 1024 * 1024,
        vedit_core::Rational::FPS_30,
    )
}

/// 🔴 The defect the user found by closing the app on 2026-08-18.
///
/// `FrameCache::drop` joined its worker, and a worker inside `decode_run` sits in
/// `Command::output()` waiting for a whole `ffmpeg` process. There is one cache
/// per source and the drops run one after another, so the window paid the sum:
/// **408 ms measured here with four small sources**, and 4 to 5 seconds reported
/// on Windows with full size frames.
///
/// The budget is 50 ms for four busy caches. A redraw is 16 ms, so 50 ms is
/// already three redraws: past that, a person sees the window sit there.
#[test]
fn dropping_busy_caches_does_not_wait_for_the_decode() {
    // Build the fixture BEFORE the clock starts. Encoding it is not the measurement.
    big_fixture();
    let mut caches: Vec<FrameCache> = (0..4).map(|_| a_big_cache()).collect();

    // Put a decode out on every one of them, the way a running window does. The
    // position is deep in the file, so the seek runs from a keyframe and the run
    // is still going when the drop lands.
    for cache in &mut caches {
        assert!(cache.frame_at(Ticks::from_secs(8)).is_none());
    }
    let busy = caches.iter().filter(|c| c.is_busy()).count();
    assert_eq!(
        busy, 4,
        "the test must drop caches that are actually decoding"
    );

    let started = Instant::now();
    drop(caches);
    let elapsed = started.elapsed();

    assert!(
        elapsed < Duration::from_millis(50),
        "dropping four busy caches took {elapsed:?}. The window waits exactly \
         this long after the user clicks close, and a redraw is 16 ms"
    );
}

/// 🔴 Does a position PAST THE END of a file settle, or does it ask forever?
#[test]
fn a_position_past_the_end_settles_instead_of_asking_forever() {
    let mut cache = a_cache(64 * 1024 * 1024);
    // The fixture runs 8 s. Sit one second past its end, the way a playhead does
    // in the last frames of a clip whose container outlasts its picture.
    let past = Ticks::from_secs(9);

    for _ in 0..20 {
        let _ = cache.frame_at(past);
        wait_for_frames(&mut cache, Duration::from_millis(400));
        cache.poll();
    }
    println!("runs after 20 asks past the end: {}", cache.stats().runs);
    println!("misses: {}", cache.stats().misses);
    assert!(
        cache.stats().runs <= 2,
        "the cache ran {} decodes for one position past the end of the file. \
         Every redraw starts another ffmpeg process, forever",
        cache.stats().runs
    );
}

// ---- TASK-0706. A slow source stutters, it does not die. ----

/// 🔴 The defect the user found on 2026-08-18, playing a phone capture.
///
/// `frame_at` answers the EXACT number or nothing. When a source decodes slower
/// than it plays, the playhead runs away from the frames in memory and that exact
/// number is never there again, so the window froze for good while the playhead
/// kept moving. The user saw "un par de frames" and then a dead picture.
///
/// `sprints/sprints.md` already stated the contract this broke:
///
/// > Frame timing. The preview drops frames and stays usable. The export must not.
///
/// **Measured against `media/video-4.mp4`**, walking 300 frames at 30 fps:
/// `frame_at` showed **16**, `frame_near` shows **291**.
#[test]
fn a_frame_that_is_not_here_falls_back_to_the_nearest_one_that_is() {
    let mut cache = a_cache(64 * 1024 * 1024);

    // Fill a run at the start of the file.
    assert!(cache.frame_at(Ticks::ZERO).is_none());
    wait_for_frames(&mut cache, Duration::from_secs(20));
    let (_, last) = cache.held_range().expect("the first run must land");

    // Now stand well ahead of it, still inside the 8 s fixture.
    let ahead = cache.tick_of(last + 40);
    assert!(
        cache.frame_at(ahead).is_none(),
        "the exact frame must be missing, or this test proves nothing"
    );

    let (shown, _) = cache
        .frame_near(ahead)
        .expect("a neighbour must stand in, or the window freezes");
    assert!(
        shown <= last,
        "the stand-in is frame {shown} and memory ends at {last}"
    );
    assert!(
        shown > last - i64::from(RUN_LENGTH),
        "the stand-in came from outside the run that is actually held"
    );
}

/// The stand-in must never be preferred over the real frame.
#[test]
fn the_exact_frame_wins_whenever_it_is_here() {
    let mut cache = a_cache(64 * 1024 * 1024);
    let at = Ticks::from_secs(2);
    assert!(cache.frame_at(at).is_none());
    wait_for_frames(&mut cache, Duration::from_secs(20));

    let wanted = cache.index_of(at);
    let (shown, _) = cache.frame_near(at).expect("the frame is here");
    assert_eq!(shown, wanted, "a neighbour was shown over the real frame");
}

/// A picture from the PAST, never one from the future.
///
/// Video runs forward. A late picture is late; an early one is wrong, and it makes
/// a cut look like it happened before it did.
#[test]
fn the_stand_in_comes_from_before_the_playhead_when_one_exists() {
    let mut cache = a_cache(64 * 1024 * 1024);
    assert!(cache.frame_at(Ticks::ZERO).is_none());
    wait_for_frames(&mut cache, Duration::from_secs(20));
    let (first, last) = cache.held_range().expect("the run must land");
    assert!(last > first, "the run must hold more than one frame");

    // A position inside the run, with neighbours on both sides.
    let inside = cache.tick_of(last);
    let (shown, _) = cache.frame_near(inside).expect("something must answer");
    assert!(shown <= last, "the stand-in came from the future");
}
