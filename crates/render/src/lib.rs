//! GPU composite, text, and the export path.
//!
//! # The canvas is a parameter
//!
//! The signature is `composite(&Document, Aspect, size, t)`. **The document holds
//! no canvas size.** One project renders to 16:9 and to 9:16 through one code
//! path. If a pixel size reaches the document, the second export becomes a
//! second renderer, and the two drift apart on the first feature that follows.
//!
//! # Preview green is not export green
//!
//! The preview and the export share this composite and split at the readback.
//! Four faults live at that seam and none of them shows up on screen: the color
//! range and matrix, the aspect fit, the frame timing, and the audio drift.
//! `sprints/sprints.md` holds the rule that follows from it.
//!
//! `TASK-0301` adds the composite. The arithmetic lives in [`layout`], which any
//! machine can test, and the drawing lives next to it.
//!
//! `TASK-0302` adds [`export`], which takes the composited frames out of the
//! process and into `ffmpeg`. That is the seam the whole sprint exists to test.

pub mod compositor;
pub mod export;
pub mod layout;

pub use compositor::{Canvas, ComposeError, Compositor, Layer};
pub use export::{
    EXPORT_RATES, Encoder, ExportError, ExportReport, ExportSettings, export_document, frame_count,
    output_name, parse_rate, tag_of,
};
pub use layout::{LayerSpec, Placement, audio_spans, layers_at, place, preset_for};
