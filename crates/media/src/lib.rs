//! Probe, decode, frame cache, and audio.
//!
//! This is the only crate that talks to a codec. It reports what a file IS, and
//! it hands out frames. It never decides what the timeline shows.
//!
//! Two traps live here, and `CLAUDE.md` names both:
//!
//! - **VFR.** Phone and OBS captures carry a variable frame rate. The probe
//!   reads the packet timestamps, because the container header often lies.
//! - **Seek.** A decoder cannot jump to any frame. It decodes from the previous
//!   GOP keyframe. Without a cache, the scrub is unusable.
//!
//! Decision `D1` picked our own engine: `wgpu` composites and the ffmpeg command
//! line decodes. This crate is the side that talks to ffmpeg.
//!
//! `TASK-0202` adds the decode. The probe is here today.

pub mod audio;
pub mod cache;
pub mod decode;
pub mod probe;

pub use audio::{
    AudioError, AudioReport, AudioSpan, EXPORT_SAMPLE_RATE, mux, render_timeline, samples_for,
    ticks_for,
};
pub use cache::{CacheStats, DEFAULT_BYTE_CAP, FrameCache, PREFETCH_BELOW, RUN_LENGTH};
pub use decode::{
    ColourInterpretation, ColourMatrix, ColourRange, DecodeError, Frame, decode_frame,
    decode_frame_as, decode_run, frame_bytes, interpret_colour, write_colour_bars,
};
pub use probe::{MediaInfo, ProbeError, VfrReport, probe};
