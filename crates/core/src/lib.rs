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

pub mod cmd;
pub mod edl;
pub mod project;
pub mod time;

pub use cmd::{Cmd, EditError, Undo, UndoStack};
pub use edl::{
    Aspect, Clip, ClipId, ClipSource, Crop, Document, Ease, FitMode, Keyframe, Prop, TextAlign,
    TextStyle, Track, TrackId, TrackKind, Transform, Value,
};
pub use project::{FILE_VERSION, ProjectError};
pub use time::{Rational, TICKS_PER_SECOND, Ticks};
