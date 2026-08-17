//! Print what the probe says about a file.
//!
//! ```bash
//! cargo run -p vedit-media --example probe -- path/to/take.mp4
//! ```
//!
//! This is the same call the MCP tool `media.probe` makes in sprint 002. It
//! exists so a person can check the report against `ffprobe` by hand.

use vedit_core::{TICKS_PER_SECOND, Ticks};

fn main() -> std::process::ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: probe <file>");
        return std::process::ExitCode::from(2);
    };

    match vedit_media::probe(&path) {
        Ok(info) => {
            println!("path            {}", info.path.display());
            println!(
                "duration        {} ticks = {}   (the whole file)",
                info.duration.0,
                as_clock(info.duration)
            );
            println!(
                "  picture only  {} ticks = {}",
                info.video_duration.0,
                as_clock(info.video_duration)
            );
            println!("size            {}x{}", info.width, info.height);
            println!("pixel format    {}", info.pixel_format);
            println!(
                "colour          space {} · range {}",
                info.color_space.as_deref().unwrap_or("(none declared)"),
                info.color_range.as_deref().unwrap_or("(none declared)")
            );
            println!(
                "declared rate   {} fps   <- the container CLAIM, it can lie",
                info.declared_frame_rate
            );
            println!("average rate    {} fps", info.average_frame_rate);
            println!(
                "audio           {}",
                if info.has_audio {
                    format!("yes, {} Hz", info.sample_rate.unwrap_or(0))
                } else {
                    "none".to_owned()
                }
            );
            println!();
            println!(
                "VFR             {}",
                if info.vfr.is_vfr {
                    "YES — the frames are spaced irregularly"
                } else {
                    "no — the frames are evenly spaced"
                }
            );
            println!(
                "  median gap    {} ticks = {} fps",
                info.vfr.median_gap.0,
                gap_as_rate(info.vfr.median_gap)
            );
            println!("  worst gap off {} ticks", info.vfr.max_deviation.0);
            println!("  gaps read     {}", info.vfr.samples);
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// A clock reading, in minutes, seconds and milliseconds.
///
/// 🔴 **The remainder is printed in MILLISECONDS, never in ticks.** An earlier
/// version printed the raw tick remainder, so 9.92 seconds came out as
/// `0:09.82800`, which every reader takes for 9.828 seconds. A number that reads
/// as the wrong number is worse than no number.
fn as_clock(at: Ticks) -> String {
    let total = at.0 / TICKS_PER_SECOND;
    let rest = (at.0 % TICKS_PER_SECOND).abs();
    let milliseconds = rest * 1000 / TICKS_PER_SECOND;
    format!("{}:{:02}.{milliseconds:03}", total / 60, total % 60)
}

/// Turn one gap between frames into a rate, with no float in the sum.
fn gap_as_rate(gap: Ticks) -> String {
    if gap.0 <= 0 {
        return "(none)".to_owned();
    }
    // Two decimal places, computed in integers.
    let hundredths = TICKS_PER_SECOND * 100 / gap.0;
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}
