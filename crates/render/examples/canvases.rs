//! Composite one frame of a real file to both canvases, and write both.
//!
//! ```bash
//! cargo run -p vedit-render --example canvases -- media/video-2.mp4 3
//! ```
//!
//! 🔑 **The same frame, the same numbers, two shapes, no edit in between.** That
//! is the promise of the sprint, and this is the picture of it.

use vedit_core::{Aspect, FitMode, Ticks, Transform};
use vedit_media::{decode_frame, probe};
use vedit_render::{Compositor, Layer, place, preset_for};

fn main() -> std::process::ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: canvases <file> [seconds]");
        return std::process::ExitCode::from(2);
    };
    let seconds: i64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);

    let info = match probe(&path) {
        Ok(info) => info,
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let frame = match decode_frame(&info, Ticks::from_secs(seconds)) {
        Ok(frame) => frame,
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let compositor = match Compositor::new() {
        Ok(compositor) => compositor,
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    println!("GPU: {}", compositor.adapter());
    println!("source: {}x{}", frame.width, frame.height);

    for (aspect, name) in [
        (Aspect::Landscape, "shots/canvas-16x9.png"),
        (Aspect::Portrait, "shots/canvas-9x16.png"),
    ] {
        let size = preset_for(aspect);
        let placement = place(
            (frame.width, frame.height),
            size,
            FitMode::Cover,
            Transform::default(),
        );
        let canvas = match compositor.compose(
            &[Layer {
                frame: &frame,
                placement,
            }],
            size,
        ) {
            Ok(canvas) => canvas,
            Err(error) => {
                eprintln!("{error}");
                return std::process::ExitCode::FAILURE;
            }
        };
        if let Err(error) = image::save_buffer(
            name,
            &canvas.rgba,
            canvas.width,
            canvas.height,
            image::ExtendedColorType::Rgba8,
        ) {
            eprintln!("cannot write {name}: {error}");
            return std::process::ExitCode::FAILURE;
        }
        println!(
            "{name}  {}x{}  drawn {:.0}x{:.0}",
            canvas.width, canvas.height, placement.width, placement.height
        );
    }
    std::process::ExitCode::SUCCESS
}
