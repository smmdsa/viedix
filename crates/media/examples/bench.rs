//! How long a decode takes, measured on this machine.
//!
//! ```bash
//! cargo run --release -p vedit-media --example bench -- media/video-2.mp4
//! ```
//!
//! The cache of `TASK-0204` is sized from these numbers. A cache built against a
//! guess is a cache that helps in the wrong place.

use std::time::Instant;

use vedit_core::Ticks;
use vedit_media::{decode_frame, probe};

fn main() -> std::process::ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: bench <file>");
        return std::process::ExitCode::from(2);
    };

    let info = match probe(&path) {
        Ok(info) => info,
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    println!(
        "{} · {}x{} · {}",
        info.path.display(),
        info.width,
        info.height,
        info.declared_frame_rate
    );

    // One warm run first. The very first call on a cold machine pays for loading
    // the ffmpeg libraries, and that cost is not what we are measuring.
    let _ = decode_frame(&info, Ticks::ZERO);

    let mut worst = 0_u128;
    let mut total = 0_u128;
    let runs = 10_u32;
    for step in 0..runs {
        // Walk across the file, so no two decodes ask for the same frame.
        let at = Ticks(info.video_duration.0 * i64::from(step) / i64::from(runs));
        let started = Instant::now();
        match decode_frame(&info, at) {
            Ok(frame) => {
                let elapsed = started.elapsed().as_millis();
                total += elapsed;
                worst = worst.max(elapsed);
                println!(
                    "  {:>3} ms   at {:>8} ticks   {} bytes",
                    elapsed,
                    at.0,
                    frame.rgba.len()
                );
            }
            Err(error) => println!("  failed at {}: {error}", at.0),
        }
    }
    println!(
        "\naverage {} ms · worst {worst} ms",
        total / u128::from(runs)
    );
    println!(
        "a scrub redraws about 60 times a second, which leaves 16 ms a frame. \
         A decode of {} ms cannot sit on the UI thread.",
        total / u128::from(runs)
    );
    std::process::ExitCode::SUCCESS
}
