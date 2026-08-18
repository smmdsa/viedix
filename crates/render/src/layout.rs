//! Where a clip lands on a canvas, in pixels.
//!
//! # This module is the whole reason the document has no canvas
//!
//! A clip states WHERE it sits as a fraction. This turns that fraction into
//! pixels for the canvas it was handed. The same clip, the same numbers, two
//! different canvases, and neither one needed a second edit.
//!
//! **Everything here is arithmetic.** No GPU, no file, no window. It is the part
//! of the composite that can be proved, so it is separated from the part that can
//! only be looked at.

use vedit_core::{Aspect, Clip, ClipSource, Crop, Document, FitMode, Ticks, TrackKind, Transform};
use vedit_media::AudioSpan;

/// The pixel size the export writes for an aspect.
///
/// 🔴 **These live here and never in `vedit-core`.** The document knows the shape
/// of the output and nothing about its size, which is what lets one project fill
/// a phone and a monitor.
#[must_use]
pub const fn preset_for(aspect: Aspect) -> (u32, u32) {
    match aspect {
        Aspect::Landscape => (1920, 1080),
        Aspect::Portrait => (1080, 1920),
    }
}

/// Where one picture goes on the canvas, in pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placement {
    /// The centre of the picture, across the canvas.
    pub centre_x: f32,
    /// The centre of the picture, down the canvas.
    pub centre_y: f32,
    /// How wide the picture is drawn.
    pub width: f32,
    /// How tall the picture is drawn.
    pub height: f32,
    /// The turn, clockwise.
    pub rotation_deg: f32,
    /// How solid it is drawn.
    pub opacity: f32,
    /// Which part of the SOURCE lands inside that rectangle.
    ///
    /// 🔑 **It travels here so there is one source of truth.** The compositor
    /// turns it straight into the `uv` corners of the quad, and the same value
    /// already decided the size above. Two copies would disagree the day one of
    /// them changed.
    pub crop: Crop,
}

impl Placement {
    /// Whether the picture covers the whole canvas with nothing left over.
    #[must_use]
    pub fn fills(&self, canvas: (u32, u32)) -> bool {
        let (width, height) = (canvas.0 as f32, canvas.1 as f32);
        // A pixel of slack, because the arithmetic ends in floats.
        self.width >= width - 1.0 && self.height >= height - 1.0
    }

    /// Whether bars are left on some side.
    #[must_use]
    pub fn letterboxes(&self, canvas: (u32, u32)) -> bool {
        let (width, height) = (canvas.0 as f32, canvas.1 as f32);
        self.width < width - 1.0 || self.height < height - 1.0
    }
}

/// Work out where a source picture lands on a canvas.
///
/// `Cover` fills and crops. `Contain` fits and leaves bars. `Stretch` fills and
/// changes the shape. `Transform::scale` multiplies whichever the fit chose, so
/// a clip can punch in on a face for the tall cut and stay wide in the other.
#[must_use]
pub fn place(
    source: (u32, u32),
    canvas: (u32, u32),
    fit: FitMode,
    transform: Transform,
    crop: Crop,
) -> Placement {
    // 🔴 **The fit reads the CROPPED size, never the whole source.** A 400x400
    // region of a 1920x1080 file is a square, and `Cover` that measured the file
    // would scale it as if it were 16:9 and cut the region a second time. The
    // user chose that region; the arithmetic does not get to choose again.
    let kept = if crop.is_valid() { crop } else { Crop::WHOLE };
    let (source_w, source_h) = (
        source.0.max(1) as f32 * kept.width(),
        source.1.max(1) as f32 * kept.height(),
    );
    let (source_w, source_h) = (source_w.max(1.0), source_h.max(1.0));
    let (canvas_w, canvas_h) = (canvas.0.max(1) as f32, canvas.1.max(1) as f32);
    let (across, down) = (canvas_w / source_w, canvas_h / source_h);

    let (scale_x, scale_y) = match fit {
        FitMode::Cover => {
            let scale = across.max(down);
            (scale, scale)
        }
        FitMode::Contain => {
            let scale = across.min(down);
            (scale, scale)
        }
        FitMode::Stretch => (across, down),
    };

    Placement {
        centre_x: transform.x() * canvas_w,
        centre_y: transform.y() * canvas_h,
        width: source_w * scale_x * transform.scale(),
        height: source_h * scale_y * transform.scale(),
        rotation_deg: transform.rotation_deg(),
        opacity: transform.opacity(),
        crop: kept,
    }
}

/// One picture to draw, and where it goes.
#[derive(Clone, Debug)]
pub struct LayerSpec {
    /// The file to read.
    pub source: std::path::PathBuf,
    /// Where inside that file the frame sits.
    pub source_at: Ticks,
    /// What the clip does with the space it does not fill.
    pub fit: FitMode,
    /// The framing for the aspect that was asked for.
    pub transform: Transform,
    /// The part of the source to show, for the aspect that was asked for.
    pub crop: Crop,
}

/// What to draw at one tick, for one aspect, bottom lane first.
///
/// 🔑 **The aspect reaches every clip here.** A clip with an override for the
/// tall cut takes it, and one without takes its shared framing. That fallback is
/// the whole mechanism behind two exports from one edit.
#[must_use]
pub fn layers_at(document: &Document, aspect: Aspect, at: Ticks) -> Vec<LayerSpec> {
    document
        .tracks()
        .iter()
        .filter(|track| track.kind() == TrackKind::Video)
        .flat_map(|track| track.clips())
        .filter(|clip| clip.covers(at))
        .filter_map(|clip| build_layer(clip, aspect, at))
        .collect()
}

/// Every piece of sound the timeline holds, in the order the tracks sit.
///
/// 🔴 **A clip carries its source's sound, whatever track it sits on.** The user
/// drops a file on the video track and expects to hear it. A rule that only read
/// `TrackKind::Audio` would export the picture of a clip and drop its voice, and
/// the file would play without one word of warning.
///
/// A text clip carries no source, so it carries no sound. A source with no audio
/// stream is skipped later, by the renderer that probes it.
#[must_use]
pub fn audio_spans(document: &Document) -> Vec<AudioSpan> {
    document
        .tracks()
        .iter()
        .flat_map(|track| track.clips())
        .filter_map(|clip| match clip.source() {
            ClipSource::Media {
                path,
                source_in,
                source_out,
            } => Some(AudioSpan {
                source: path.clone(),
                source_in: *source_in,
                source_out: *source_out,
                at: clip.start(),
            }),
            ClipSource::Text { .. } => None,
        })
        .collect()
}

fn build_layer(clip: &Clip, aspect: Aspect, at: Ticks) -> Option<LayerSpec> {
    Some(LayerSpec {
        source: clip.path()?.to_path_buf(),
        source_at: clip.source_position(at)?,
        fit: clip.fit(),
        transform: clip.transform_for(aspect),
        crop: clip.crop_for(aspect),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wide source, the shape most footage arrives in.
    const WIDE: (u32, u32) = (1920, 1080);
    /// One of the user's real files, which is not 16:9 at all.
    const REAL: (u32, u32) = (1418, 754);

    #[test]
    fn the_presets_are_the_two_shapes_of_the_sprint() {
        assert_eq!(preset_for(Aspect::Landscape), (1920, 1080));
        assert_eq!(preset_for(Aspect::Portrait), (1080, 1920));
    }

    /// 🔴 The `Done when` of TASK-0301, first half.
    #[test]
    fn a_cover_clip_fills_both_canvases_with_no_bars() {
        for source in [WIDE, REAL] {
            for aspect in Aspect::ALL {
                let canvas = preset_for(aspect);
                let placed = place(
                    source,
                    canvas,
                    FitMode::Cover,
                    Transform::default(),
                    Crop::WHOLE,
                );
                assert!(
                    placed.fills(canvas),
                    "a {source:?} source does not fill {canvas:?}: it is drawn \
                     {}x{}",
                    placed.width,
                    placed.height
                );
                assert!(
                    !placed.letterboxes(canvas),
                    "a Cover clip left bars on {canvas:?}"
                );
            }
        }
    }

    /// 🔴 The `Done when` of TASK-0301, second half.
    ///
    /// The first version of this test demanded bars in every case, and it failed
    /// on a 1920x1080 source in a 1920x1080 canvas. **That failure was the test
    /// being wrong, not the code**: when the two shapes match, `Contain` has
    /// nothing to leave over. The promise of `Contain` is that nothing is cropped;
    /// bars are what that costs when the shapes differ.
    #[test]
    fn a_contain_clip_crops_nothing_and_leaves_bars_when_the_shapes_differ() {
        for source in [WIDE, REAL] {
            for aspect in Aspect::ALL {
                let canvas = preset_for(aspect);
                let placed = place(
                    source,
                    canvas,
                    FitMode::Contain,
                    Transform::default(),
                    Crop::WHOLE,
                );

                // The promise: the whole picture is on the canvas.
                assert!(
                    placed.width <= canvas.0 as f32 + 1.0 && placed.height <= canvas.1 as f32 + 1.0,
                    "a {source:?} source spilled out of {canvas:?}"
                );

                let source_shape = source.0 as f32 / source.1 as f32;
                let canvas_shape = canvas.0 as f32 / canvas.1 as f32;
                if (source_shape - canvas_shape).abs() > 0.01 {
                    assert!(
                        placed.letterboxes(canvas),
                        "a {source:?} source in {canvas:?} left no bars, so \
                         something was cropped that Contain promised to keep"
                    );
                } else {
                    assert!(
                        placed.fills(canvas),
                        "the shapes match, so it must fill with no bars at all"
                    );
                }
            }
        }
    }

    /// The case that broke the test above, kept on purpose.
    #[test]
    fn a_source_that_matches_the_canvas_fills_it_under_every_fit() {
        let canvas = preset_for(Aspect::Landscape);
        for fit in [FitMode::Cover, FitMode::Contain, FitMode::Stretch] {
            let placed = place(canvas, canvas, fit, Transform::default(), Crop::WHOLE);
            assert!((placed.width - canvas.0 as f32).abs() < 1.0, "{fit:?}");
            assert!((placed.height - canvas.1 as f32).abs() < 1.0, "{fit:?}");
        }
    }

    #[test]
    fn a_stretch_clip_takes_the_canvas_exactly() {
        for aspect in Aspect::ALL {
            let canvas = preset_for(aspect);
            let placed = place(
                REAL,
                canvas,
                FitMode::Stretch,
                Transform::default(),
                Crop::WHOLE,
            );
            assert!((placed.width - canvas.0 as f32).abs() < 1.0);
            assert!((placed.height - canvas.1 as f32).abs() < 1.0);
        }
    }

    #[test]
    fn the_centre_of_the_canvas_is_the_middle_of_any_canvas() {
        for aspect in Aspect::ALL {
            let canvas = preset_for(aspect);
            let placed = place(
                WIDE,
                canvas,
                FitMode::Cover,
                Transform::default(),
                Crop::WHOLE,
            );
            assert!((placed.centre_x - canvas.0 as f32 / 2.0).abs() < 1.0);
            assert!((placed.centre_y - canvas.1 as f32 / 2.0).abs() < 1.0);
        }
    }

    #[test]
    fn a_scale_above_one_punches_in_on_both_canvases() {
        let framing = Transform::new(0.5, 0.35, 2.0, 0.0, 1.0);
        for aspect in Aspect::ALL {
            let canvas = preset_for(aspect);
            let plain = place(
                WIDE,
                canvas,
                FitMode::Cover,
                Transform::default(),
                Crop::WHOLE,
            );
            let punched = place(WIDE, canvas, FitMode::Cover, framing, Crop::WHOLE);
            assert!((punched.width - plain.width * 2.0).abs() < 1.0);
            assert!(
                punched.centre_y < plain.centre_y,
                "it must move up as asked"
            );
        }
    }
}
