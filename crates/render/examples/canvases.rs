//! Composite one frame of a real file to both canvases, and write both.
//!
//! ```bash
//! cargo run -p vedit-render --example canvases -- media/video-2.mp4 3
//! cargo run -p vedit-render --example canvases -- media/video-2.mp4 3 0.25,0,0.5,1
//! ```
//!
//! 🔑 **The same frame, the same numbers, two shapes, no edit in between.** That
//! is the promise of the sprint, and this is the picture of it.
//!
//! The third argument is a crop, `x,y,width,height`, normalized 0.0 to 1.0. It
//! writes `shots/crop-16x9.png` and `shots/crop-9x16.png` instead, and it is the
//! artifact `TASK-0502` asks a person to look at: **there is no UI to drag a crop
//! yet**, so this is the only way to see one before `TASK-0503`.

use vedit_core::{Aspect, Crop, FitMode, Ticks, Transform};
use vedit_media::{decode_frame, probe};
use vedit_render::{Compositor, Layer, place, preset_for};

fn main() -> std::process::ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: canvases <file> [seconds]");
        return std::process::ExitCode::from(2);
    };
    let seconds: i64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let crop = match args.next() {
        None => Crop::WHOLE,
        Some(text) => {
            let numbers: Vec<f32> = text
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            let Some(crop) = numbers
                .get(0..4)
                .and_then(|n| Crop::new(n[0], n[1], n[2], n[3]))
            else {
                eprintln!(
                    "a crop is x,y,width,height, normalized 0.0 to 1.0, with an \
                     area and inside the frame. Try: 0.25,0,0.5,1"
                );
                return std::process::ExitCode::from(2);
            };
            crop
        }
    };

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

    let stem = if crop.is_whole() { "canvas" } else { "crop" };
    if !crop.is_whole() {
        println!(
            "crop: {:.0}% x {:.0}% at {:.0}%,{:.0}% of the source",
            crop.width() * 100.0,
            crop.height() * 100.0,
            crop.x() * 100.0,
            crop.y() * 100.0
        );
    }
    for (aspect, name) in [
        (Aspect::Landscape, format!("shots/{stem}-16x9.png")),
        (Aspect::Portrait, format!("shots/{stem}-9x16.png")),
    ] {
        let size = preset_for(aspect);
        let placement = place(
            (frame.width, frame.height),
            size,
            FitMode::Cover,
            Transform::default(),
            crop,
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
            &name,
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
