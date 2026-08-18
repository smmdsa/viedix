//! One project, two canvases, on a real GPU.
//!
//! This is the promise of the sprint, measured: the same clip at the same tick,
//! composited to 1920x1080 and to 1080x1920, with no edit in between.
//!
//! # 🔴 These carry `#[ignore]`, and here is why
//!
//! Run them with the WINDOWS toolchain:
//!
//! ```bash
//! /mnt/c/Users/mrtia/.cargo/bin/cargo.exe test -p vedit-render \
//!     --target-dir target-windows -- --ignored
//! ```
//!
//! Measured on 2026-08-17: under WSL2 the Vulkan stack stops answering after a
//! run of window and device creations. It does not fail — **it HANGS**, with no
//! output, before the harness prints a line. `cargo test --workspace` in WSL then
//! never returns, and the whole loop stops.
//!
//! An ignored test rots if nobody runs it. **A test that hangs stops every other
//! test in the workspace**, which is worse. They run on the toolchain that
//! matches decision `D4`: develop in WSL, run on Windows.

use vedit_core::Aspect;
use vedit_core::{Crop, FitMode, Ticks, Transform};
use vedit_media::{ColourInterpretation, ColourMatrix, ColourRange, Frame};
use vedit_render::{Canvas, Compositor, Layer, place, preset_for};

/// A picture with a different colour in each corner, so a shear or a flip shows.
fn a_frame(width: u32, height: u32) -> Frame {
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let left = x < width / 2;
            let top = y < height / 2;
            let colour = match (left, top) {
                (true, true) => [255, 0, 0, 255],     // red
                (false, true) => [0, 255, 0, 255],    // green
                (true, false) => [0, 0, 255, 255],    // blue
                (false, false) => [255, 255, 0, 255], // yellow
            };
            rgba.extend_from_slice(&colour);
        }
    }
    Frame {
        width,
        height,
        rgba,
        at: Ticks::ZERO,
        colour: ColourInterpretation {
            matrix: ColourMatrix::Bt709,
            range: ColourRange::Limited,
            declared: true,
        },
    }
}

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

/// Roughly which of the four colours a pixel is.
fn corner_of(canvas: &Canvas, x: u32, y: u32) -> &'static str {
    let Some([r, g, b, _]) = canvas.pixel(x, y) else {
        return "outside";
    };
    match (r > 128, g > 128, b > 128) {
        (true, false, false) => "red",
        (false, true, false) => "green",
        (false, false, true) => "blue",
        (true, true, false) => "yellow",
        (false, false, false) => "black",
        _ => "other",
    }
}

/// 🔴 The promise of the sprint, on a GPU.
#[test]
#[ignore = "needs a GPU. Run with the Windows toolchain: see the module note"]
fn one_frame_composites_to_both_canvases() {
    let Some(compositor) = compositor() else {
        return;
    };
    let frame = a_frame(1418, 754);

    for aspect in Aspect::ALL {
        let canvas_size = preset_for(aspect);
        let placement = place(
            (frame.width, frame.height),
            canvas_size,
            FitMode::Cover,
            Transform::default(),
            Crop::WHOLE,
        );
        let canvas = compositor
            .compose(
                &[Layer {
                    frame: &frame,
                    placement,
                }],
                canvas_size,
            )
            .expect("the composite must run");

        assert_eq!((canvas.width, canvas.height), canvas_size);
        assert_eq!(
            canvas.rgba.len(),
            canvas_size.0 as usize * canvas_size.1 as usize * 4,
            "the canvas must carry exactly its own pixels, with no padding left in"
        );

        // The four quarters must land in the four quarters, on both shapes.
        let (w, h) = canvas_size;
        assert_eq!(
            corner_of(&canvas, w / 4, h / 4),
            "red",
            "{aspect:?} top left"
        );
        assert_eq!(
            corner_of(&canvas, w * 3 / 4, h / 4),
            "green",
            "{aspect:?} top right"
        );
        assert_eq!(
            corner_of(&canvas, w / 4, h * 3 / 4),
            "blue",
            "{aspect:?} bottom left"
        );
        assert_eq!(
            corner_of(&canvas, w * 3 / 4, h * 3 / 4),
            "yellow",
            "{aspect:?} bottom right"
        );
    }
}

/// 🔴 The readback padding, which only the TALL canvas can catch.
///
/// 1920 pixels is 7680 bytes and divides by 256. 1080 pixels is 4320 bytes and
/// does not: its rows come back padded to 4352. A build that copied the buffer in
/// one go would pass every 16:9 test and shear every 9:16 export.
#[test]
#[ignore = "needs a GPU. Run with the Windows toolchain: see the module note"]
fn the_row_padding_does_not_shear_the_tall_canvas() {
    let Some(compositor) = compositor() else {
        return;
    };
    let tall = preset_for(Aspect::Portrait);
    assert_eq!(tall.0, 1080, "this test exists for this width");
    assert_ne!(
        tall.0 as usize * 4 % 256,
        0,
        "1080 pixels must NOT align to 256, or this test proves nothing"
    );

    // A tall picture that exactly fills the tall canvas, so every row is known.
    let frame = a_frame(540, 960);
    let placement = place(
        (frame.width, frame.height),
        tall,
        FitMode::Cover,
        Transform::default(),
        Crop::WHOLE,
    );
    let canvas = compositor
        .compose(
            &[Layer {
                frame: &frame,
                placement,
            }],
            tall,
        )
        .expect("the composite must run");

    // A shear moves the boundary between the left and right halves by a little
    // more on every row. Walk down the canvas and find that boundary each time.
    let mut boundaries = Vec::new();
    for y in (0..tall.1).step_by(97) {
        let mut boundary = None;
        for x in 1..tall.0 {
            if corner_of(&canvas, x - 1, y) != corner_of(&canvas, x, y) {
                boundary = Some(x);
                break;
            }
        }
        if let Some(x) = boundary {
            boundaries.push((y, x));
        }
    }

    assert!(
        boundaries.len() > 5,
        "the picture has no visible boundary to measure"
    );
    let first = boundaries[0].1;
    for (y, x) in &boundaries {
        let drift = i64::from(*x) - i64::from(first);
        assert!(
            drift.abs() <= 2,
            "the boundary moved {drift} pixels by row {y}. The rows are being read \
             with their padding still in, and the picture is sheared"
        );
    }
}

/// Two canvases, one document, and the vertical one is not a crop of the other.
#[test]
#[ignore = "needs a GPU. Run with the Windows toolchain: see the module note"]
fn the_two_canvases_are_different_pictures_of_the_same_frame() {
    let Some(compositor) = compositor() else {
        return;
    };
    let frame = a_frame(1418, 754);

    let mut sizes = Vec::new();
    for aspect in Aspect::ALL {
        let canvas_size = preset_for(aspect);
        let placement = place(
            (frame.width, frame.height),
            canvas_size,
            FitMode::Cover,
            Transform::default(),
            Crop::WHOLE,
        );
        let canvas = compositor
            .compose(
                &[Layer {
                    frame: &frame,
                    placement,
                }],
                canvas_size,
            )
            .expect("the composite must run");
        sizes.push((canvas.width, canvas.height, canvas.rgba.len()));
    }
    assert_eq!(sizes[0].0, 1920);
    assert_eq!(sizes[1].0, 1080);
    assert_ne!(sizes[0], sizes[1], "the two exports must not be one export");
}

/// An empty timeline gives a black canvas, never a transparent one.
#[test]
#[ignore = "needs a GPU. Run with the Windows toolchain: see the module note"]
fn a_canvas_with_no_layers_is_black_and_opaque() {
    let Some(compositor) = compositor() else {
        return;
    };
    let canvas = compositor
        .compose(&[], (320, 180))
        .expect("the composite must run");

    assert_eq!(canvas.rgba.len(), 320 * 180 * 4);
    assert_eq!(
        canvas.pixel(160, 90),
        Some([0, 0, 0, 255]),
        "an encoder cannot express a transparent hole, so the canvas must not \
         hand it one"
    );
}

#[test]
#[ignore = "needs a GPU. Run with the Windows toolchain: see the module note"]
fn a_canvas_with_no_area_is_refused_instead_of_drawn() {
    let Some(compositor) = compositor() else {
        return;
    };
    assert!(compositor.compose(&[], (0, 1080)).is_err());
    assert!(compositor.compose(&[], (1920, 0)).is_err());
}

// ---- TASK-0502. The crop becomes the uv range of the quad. ----

/// 🔴 The `Done when` of TASK-0502: a crop of the top left quarter reads back as
/// ONE colour.
///
/// The fixture puts a different colour in each corner precisely so this cannot
/// pass by accident. A crop that was ignored gives four colours. A crop applied
/// upside down gives blue. A crop applied at the wrong scale gives two.
#[test]
#[ignore = "needs a GPU. Run with the Windows toolchain: see the module note"]
fn a_crop_of_the_top_left_quarter_reads_back_as_one_colour() {
    let Some(compositor) = compositor() else {
        return;
    };
    let frame = a_frame(1418, 754);
    let quarter = Crop::new(0.0, 0.0, 0.5, 0.5).expect("a valid crop");

    for aspect in Aspect::ALL {
        let canvas_size = preset_for(aspect);
        let placement = place(
            (frame.width, frame.height),
            canvas_size,
            FitMode::Cover,
            Transform::default(),
            quarter,
        );
        let canvas = compositor
            .compose(
                &[Layer {
                    frame: &frame,
                    placement,
                }],
                canvas_size,
            )
            .expect("the composite must run");

        // Nine points across the canvas. Every one of them must be red.
        for (fx, fy) in [
            (0.1, 0.1),
            (0.5, 0.1),
            (0.9, 0.1),
            (0.1, 0.5),
            (0.5, 0.5),
            (0.9, 0.5),
            (0.1, 0.9),
            (0.5, 0.9),
            (0.9, 0.9),
        ] {
            let x = (canvas_size.0 as f32 * fx) as u32;
            let y = (canvas_size.1 as f32 * fy) as u32;
            assert_eq!(
                corner_of(&canvas, x, y),
                "red",
                "{aspect:?} at {fx} {fy}: the crop did not reach the sampler"
            );
        }
    }
}

/// 🔴 The fit must measure the CROPPED region, not the file.
///
/// A 754x754 square region of a 1418x754 source is a square. `Cover` that read
/// the file would scale it as if it were still 1,88 wide and cut the region a
/// second time, throwing away the sides the user chose to keep.
#[test]
#[ignore = "needs a GPU. Run with the Windows toolchain: see the module note"]
fn a_square_region_of_a_wide_source_is_placed_as_a_square() {
    let Some(compositor) = compositor() else {
        return;
    };
    let frame = a_frame(1418, 754);
    // 754 of 1418 across, all of the height: a square, taken from the middle.
    let side = 754.0 / 1418.0;
    let square = Crop::new((1.0 - side) / 2.0, 0.0, side, 1.0).expect("a valid crop");

    let canvas_size = preset_for(Aspect::Landscape);
    let placement = place(
        (frame.width, frame.height),
        canvas_size,
        FitMode::Contain,
        Transform::default(),
        square,
    );
    // `Contain` on a square region of a wide canvas fits the HEIGHT and leaves
    // bars at the sides. The drawn rectangle must therefore be square.
    let ratio = placement.width / placement.height;
    assert!(
        (ratio - 1.0).abs() < 0.01,
        "the square region was drawn at {ratio:.3} to 1. The fit measured the \
         file instead of the region"
    );
    assert!(
        placement.height >= canvas_size.1 as f32 - 1.0,
        "a contained square must fill the height of a wide canvas"
    );

    let canvas = compositor
        .compose(
            &[Layer {
                frame: &frame,
                placement,
            }],
            canvas_size,
        )
        .expect("the composite must run");
    // The middle column of the source holds red and green above, blue and yellow
    // below. The centre of the canvas must not be black: the picture is there.
    assert_ne!(
        corner_of(&canvas, canvas_size.0 / 2, canvas_size.1 / 2),
        "black",
        "the centre of the canvas is empty, so the square landed somewhere else"
    );
    // And the far left must be black, because a square cannot fill a 16:9 canvas.
    assert_eq!(
        corner_of(&canvas, 2, canvas_size.1 / 2),
        "black",
        "a square region filled a wide canvas, so it was stretched"
    );
}
