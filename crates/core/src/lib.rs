//! The document of the editor.
//!
//! This crate holds the project and nothing else: time, tracks, clips,
//! transforms, the command bus, and undo. It knows no texture, no codec, and no
//! widget.
//!
//! # The two rules of this crate
//!
//! 1. **Every mutation passes through `Document::apply`.** The UI and the MCP
//!    server both send a command. Neither one writes a field. Undo, autosave,
//!    and the MCP tool schema all come out of that one method.
//! 2. **Time is `Ticks(i64)` in base 90000, never `f64`.** Float drift on a
//!    timeline stays invisible for an hour, and then it costs days.
//!
//! A third rule guards the first two: this crate depends on `serde`,
//! `serde_json`, and `thiserror`, and on nothing else. `tests/dependencies.rs`
//! fails the build when that list grows.
//!
//! `TASK-0105` adds the command bus, and `TASK-0106` the file on disk.

pub mod edl;
pub mod time;

pub use edl::{
    Aspect, Clip, ClipId, ClipSource, Document, FitMode, Track, TrackId, TrackKind, Transform,
};
pub use time::{Rational, TICKS_PER_SECOND, Ticks};
