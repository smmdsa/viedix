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
//! The crate is empty today. `TASK-0201` adds the probe, and it waits on
//! decision `D1`.
