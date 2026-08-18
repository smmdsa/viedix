//! The command bus.
//!
//! 🔑 **Every change to the project is a [`Cmd`], and [`Document::apply`] is the
//! only thing that runs one.** The UI sends a command. The MCP server sends a
//! command. Neither one writes a field.
//!
//! Three features fall out of that single method, and none of them costs extra
//! work:
//!
//! - **Undo.** `apply` returns the command that reverses what it just did.
//! - **Autosave.** A command is `serde`, so a log of commands is a log of the
//!   session.
//! - **The MCP tools.** Each tool wraps one variant, and adds no logic. A tool
//!   that computed something would disagree with the UI on the day one of them
//!   changed.
//!
//! **If the UI writes one field directly, each of those three grows its own copy
//! of the rule, and the copies drift apart.** `tests/api_surface.rs` reads the
//! source and fails when a second public mutator appears.
//!
//! # The inverse is a command too
//!
//! `apply` returns [`Undo`], and an `Undo` holds commands. A split needs two
//! commands to reverse it: remove the right half, and give the left half its
//! range back. [`Cmd::Batch`] carries that, and it reverses in reverse order.

use serde::{Deserialize, Serialize};

use crate::edl::{
    Clip, ClipId, ClipSource, Crop, Document, Ease, FitMode, Keyframe, Prop, TextStyle, TrackId,
    TrackKind, Transform, Value,
};
use crate::time::{Rational, Ticks};
use std::path::PathBuf;

/// A change to the project.
///
/// The first six variants are what a user asks for. The last four exist so that
/// every command has an inverse that is also a command.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Cmd {
    /// Add a track.
    AddTrack {
        /// The name the user sees.
        name: String,
        /// Picture or sound.
        kind: TrackKind,
    },
    /// Put a range of a file on a track.
    AddClip {
        /// Where it goes.
        track: TrackId,
        /// The file, as the user gave it.
        source: PathBuf,
        /// Where it starts on the timeline.
        at: Ticks,
        /// The first tick to read from the file.
        source_in: Ticks,
        /// The tick after the last one to read from the file.
        source_out: Ticks,
    },
    /// Change what part of the file a clip shows.
    TrimClip {
        /// The clip.
        clip: ClipId,
        /// The new first tick of the source.
        source_in: Ticks,
        /// The new tick after the last one of the source.
        source_out: Ticks,
    },
    /// Cut a clip in two at a tick on the timeline.
    SplitClip {
        /// The clip.
        clip: ClipId,
        /// Where to cut. It must sit inside the clip, and not on an edge.
        at: Ticks,
    },
    /// Draw a line of text over the canvas.
    AddText {
        /// Where it goes.
        track: TrackId,
        /// The words.
        text: String,
        /// Where it starts on the timeline.
        at: Ticks,
        /// How long it stays.
        duration: Ticks,
        /// How it looks.
        style: TextStyle,
    },
    /// Write a value of a property at a tick.
    SetKeyframe {
        /// The clip.
        clip: ClipId,
        /// The property.
        prop: Prop,
        /// Where on the timeline.
        at: Ticks,
        /// The value.
        value: Value,
        /// How it travels to the next keyframe.
        ease: Ease,
    },
    /// Remove a keyframe. The inverse of a `SetKeyframe` that wrote a new one.
    ClearKeyframe {
        /// The clip.
        clip: ClipId,
        /// The property.
        prop: Prop,
        /// Where on the timeline.
        at: Ticks,
    },
    /// Move a clip along the timeline.
    MoveClip {
        /// The clip.
        clip: ClipId,
        /// Its new start.
        to: Ticks,
    },
    /// Set the framing of a clip, for every aspect or for one.
    SetTransform {
        /// The clip.
        clip: ClipId,
        /// `None` sets the framing that both cuts share.
        aspect: Option<crate::edl::Aspect>,
        /// The framing. `None` removes an override.
        transform: Option<Transform>,
    },
    /// Set the part of the SOURCE a clip shows, for every aspect or for one.
    ///
    /// 🔴 **This is not [`Cmd::SetTransform`], and the two answer different
    /// questions.** `SetTransform` moves the clip on the canvas. This one decides
    /// which part of the source lands on the canvas at all, and it is the field
    /// that makes one source into two cameras.
    SetCrop {
        /// The clip.
        clip: ClipId,
        /// `None` sets the crop that both cuts share.
        aspect: Option<crate::edl::Aspect>,
        /// The rectangle. `None` removes an override, or resets the shared crop
        /// to the whole frame.
        crop: Option<Crop>,
    },
    /// Set what a clip does with the space it does not fill.
    SetFit {
        /// The clip.
        clip: ClipId,
        /// The new fit.
        fit: FitMode,
    },
    /// Take a clip off its track.
    RemoveClip {
        /// The clip.
        clip: ClipId,
    },
    /// Take a track out of the project, with everything on it.
    RemoveTrack {
        /// The track.
        track: TrackId,
    },
    /// Put a track back where it was, with everything on it.
    ///
    /// This variant carries a whole track, and only undo produces it.
    RestoreTrack {
        /// Where in the project it sat.
        index: usize,
        /// The track itself.
        track: Box<crate::edl::Track>,
    },
    /// Put a clip back exactly where it was.
    ///
    /// This variant carries a whole clip, and only undo produces it. A user
    /// never types this one.
    RestoreClip {
        /// The track it belongs to.
        track: TrackId,
        /// Where in the lane it sat.
        index: usize,
        /// The clip itself, with its id, its framing, and its keyframes.
        clip: Box<Clip>,
    },
    /// Set the grid the project edits on.
    ///
    /// 🔴 **This is NOT the export rate.** The export writes at a rate the user
    /// picks per file. This one decides where a cut lands when it snaps, and
    /// which positions a clip can hold at all. A build that kept the two equal
    /// could not edit at 30 and publish at 60, which the user asked for on
    /// 2026-08-17.
    ///
    /// 🔑 **It accepts any positive rate, including a slower one.** The rule
    /// that a grid never goes down lives in [`Document::raise_timebase_to`],
    /// where an import reads it. It cannot live here: undo restores whatever the
    /// project carried before, and that is often the slower rate.
    SetTimebase {
        /// The new grid.
        timebase: Rational,
    },
    /// Run several commands as one step of undo.
    Batch(Vec<Cmd>),
}

/// What reverses a command.
///
/// It holds a command, so undo runs through the same [`Document::apply`] as
/// everything else. There is no second path that could disagree with the first.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Undo(pub Cmd);

/// Why a command did not run.
///
/// **A command never panics.** It comes from a UI, from a file, or from an MCP
/// client, and none of those is trusted input.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum EditError {
    /// The track id names nothing.
    #[error("no track with id {0:?}. The project may have changed since you read it")]
    NoSuchTrack(TrackId),
    /// The clip id names nothing.
    #[error("no clip with id {0:?}. The project may have changed since you read it")]
    NoSuchClip(ClipId),
    /// The source range runs backwards or is empty.
    #[error("the source range {0:?} to {1:?} is empty or backwards. Give an out after the in")]
    EmptyRange(Ticks, Ticks),
    /// The split point is not inside the clip.
    #[error(
        "the split at {at:?} is outside clip {clip:?}, which covers {start:?} to {end:?}. \
         Move the playhead inside the clip"
    )]
    SplitOutside {
        /// The clip.
        clip: ClipId,
        /// Where the caller asked to cut.
        at: Ticks,
        /// Where the clip starts.
        start: Ticks,
        /// Where the clip ends.
        end: Ticks,
    },
    /// The command needs a file clip and got a text clip.
    #[error("clip {0:?} draws text, and this command needs a clip that reads a file")]
    NotAMediaClip(ClipId),
    /// The crop names no region of a source.
    ///
    /// 🔑 **It carries text, not a [`Crop`].** `EditError` is `Eq` so a test can
    /// compare two of them, and a `Crop` holds `f32`, which is not. An error is
    /// read by a person; it is not a place to keep the value.
    #[error(
        "the crop {rect} is not a region of a source. A crop must have an area, \
         and it must stay inside 0.0 to 1.0. The clip kept what it had"
    )]
    BadCrop {
        /// The rectangle that was asked for, written out.
        rect: String,
    },
    /// The timebase is not a frame rate.
    #[error(
        "the timebase {timebase} is not a frame rate, because a rate must be \
         positive on both sides. The project kept {kept}. Send a rate such as 30/1"
    )]
    BadTimebase {
        /// What the command asked for.
        timebase: Rational,
        /// What the project still carries.
        kept: Rational,
    },
}

impl Document {
    /// Run one command, and return what reverses it.
    ///
    /// 🔴 **This is the only public method of this crate that takes `&mut self`
    /// on the document.** `tests/api_surface.rs` reads the source and fails when
    /// a second one appears.
    ///
    /// # Errors
    ///
    /// Returns [`EditError`] when the command names something that is not there,
    /// or asks for a range that makes no sense. The document does not change
    /// when a command fails.
    pub fn apply(&mut self, cmd: Cmd) -> Result<Undo, EditError> {
        match cmd {
            Cmd::AddTrack { name, kind } => {
                let id = self.push_track(name, kind);
                Ok(Undo(Cmd::RemoveTrack { track: id }))
            }

            Cmd::AddClip {
                track,
                source,
                at,
                source_in,
                source_out,
            } => {
                if source_out <= source_in {
                    return Err(EditError::EmptyRange(source_in, source_out));
                }
                if self.track(track).is_none() {
                    return Err(EditError::NoSuchTrack(track));
                }
                let id = self.mint_clip_id();
                let clip = Clip::new(
                    id,
                    ClipSource::Media {
                        path: source,
                        source_in,
                        source_out,
                    },
                    at,
                );
                self.track_mut(track)
                    .ok_or(EditError::NoSuchTrack(track))?
                    .push_clip(clip);
                Ok(Undo(Cmd::RemoveClip { clip: id }))
            }

            Cmd::AddText {
                track,
                text,
                at,
                duration,
                style,
            } => {
                if duration <= Ticks::ZERO {
                    return Err(EditError::EmptyRange(Ticks::ZERO, duration));
                }
                if self.track(track).is_none() {
                    return Err(EditError::NoSuchTrack(track));
                }
                let id = self.mint_clip_id();
                let clip = Clip::new(
                    id,
                    ClipSource::Text {
                        text,
                        style,
                        duration,
                    },
                    at,
                );
                self.track_mut(track)
                    .ok_or(EditError::NoSuchTrack(track))?
                    .push_clip(clip);
                Ok(Undo(Cmd::RemoveClip { clip: id }))
            }

            Cmd::TrimClip {
                clip,
                source_in,
                source_out,
            } => {
                if source_out <= source_in {
                    return Err(EditError::EmptyRange(source_in, source_out));
                }
                let target = self.clip_mut(clip).ok_or(EditError::NoSuchClip(clip))?;
                let before = target.range().ok_or(EditError::NotAMediaClip(clip))?;
                target.set_range(source_in, source_out);
                Ok(Undo(Cmd::TrimClip {
                    clip,
                    source_in: before.0,
                    source_out: before.1,
                }))
            }

            Cmd::SplitClip { clip, at } => self.split(clip, at),

            Cmd::MoveClip { clip, to } => {
                let target = self.clip_mut(clip).ok_or(EditError::NoSuchClip(clip))?;
                let before = target.start();
                target.set_start(to);
                Ok(Undo(Cmd::MoveClip { clip, to: before }))
            }

            Cmd::SetCrop { clip, aspect, crop } => {
                // 🔴 Validate BEFORE the clip is found, and before anything moves.
                // A crop arrives from a command log or an MCP client, and `serde`
                // writes the fields without ever calling `Crop::new`.
                if let Some(asked) = crop
                    && !asked.is_valid()
                {
                    return Err(EditError::BadCrop {
                        rect: format!(
                            "x {} y {} w {} h {}",
                            asked.x(),
                            asked.y(),
                            asked.width(),
                            asked.height()
                        ),
                    });
                }
                // A text clip has no source, so it has nothing to cut.
                let is_media = self
                    .clip(clip)
                    .map(|(_, c)| matches!(c.source(), ClipSource::Media { .. }));
                match is_media {
                    None => return Err(EditError::NoSuchClip(clip)),
                    Some(false) => return Err(EditError::NotAMediaClip(clip)),
                    Some(true) => {}
                }
                let target = self.clip_mut(clip).ok_or(EditError::NoSuchClip(clip))?;
                match aspect {
                    None => {
                        let before = target.crop();
                        // Removing the shared crop has no meaning: every clip
                        // shows something. Treat it as a reset to the whole frame.
                        target.set_crop(crop.unwrap_or(Crop::WHOLE));
                        Ok(Undo(Cmd::SetCrop {
                            clip,
                            aspect: None,
                            crop: Some(before),
                        }))
                    }
                    Some(one) => {
                        let before = target.crop_override_for(one);
                        target.set_crop_for(one, crop);
                        Ok(Undo(Cmd::SetCrop {
                            clip,
                            aspect: Some(one),
                            crop: before,
                        }))
                    }
                }
            }

            Cmd::SetFit { clip, fit } => {
                let target = self.clip_mut(clip).ok_or(EditError::NoSuchClip(clip))?;
                let before = target.fit();
                target.set_fit(fit);
                Ok(Undo(Cmd::SetFit { clip, fit: before }))
            }

            Cmd::SetTransform {
                clip,
                aspect,
                transform,
            } => {
                let target = self.clip_mut(clip).ok_or(EditError::NoSuchClip(clip))?;
                match aspect {
                    None => {
                        let before = target.transform();
                        let Some(next) = transform else {
                            // Removing the shared framing has no meaning: every
                            // clip has one. Treat it as a reset to the default.
                            target.set_transform(Transform::default());
                            return Ok(Undo(Cmd::SetTransform {
                                clip,
                                aspect: None,
                                transform: Some(before),
                            }));
                        };
                        target.set_transform(next);
                        Ok(Undo(Cmd::SetTransform {
                            clip,
                            aspect: None,
                            transform: Some(before),
                        }))
                    }
                    Some(aspect) => {
                        let before = target.override_for(aspect);
                        target.set_transform_for(aspect, transform);
                        Ok(Undo(Cmd::SetTransform {
                            clip,
                            aspect: Some(aspect),
                            transform: before,
                        }))
                    }
                }
            }

            Cmd::SetKeyframe {
                clip,
                prop,
                at,
                value,
                ease,
            } => {
                let target = self.clip_mut(clip).ok_or(EditError::NoSuchClip(clip))?;
                let replaced = target.set_keyframe(Keyframe {
                    prop,
                    at,
                    value,
                    ease,
                });
                Ok(Undo(match replaced {
                    Some(old) => Cmd::SetKeyframe {
                        clip,
                        prop: old.prop,
                        at: old.at,
                        value: old.value,
                        ease: old.ease,
                    },
                    None => Cmd::ClearKeyframe { clip, prop, at },
                }))
            }

            Cmd::ClearKeyframe { clip, prop, at } => {
                let target = self.clip_mut(clip).ok_or(EditError::NoSuchClip(clip))?;
                Ok(Undo(match target.clear_keyframe(prop, at) {
                    Some(old) => Cmd::SetKeyframe {
                        clip,
                        prop: old.prop,
                        at: old.at,
                        value: old.value,
                        ease: old.ease,
                    },
                    // Nothing was there. Reversing nothing is an empty batch.
                    None => Cmd::Batch(Vec::new()),
                }))
            }

            Cmd::RemoveClip { clip } => {
                let track = self
                    .track_of_clip(clip)
                    .ok_or(EditError::NoSuchClip(clip))?;
                let (index, taken) = self
                    .track_mut(track)
                    .ok_or(EditError::NoSuchTrack(track))?
                    .remove_clip(clip)
                    .ok_or(EditError::NoSuchClip(clip))?;
                Ok(Undo(Cmd::RestoreClip {
                    track,
                    index,
                    clip: Box::new(taken),
                }))
            }

            Cmd::RestoreClip { track, index, clip } => {
                let id = clip.id();
                self.track_mut(track)
                    .ok_or(EditError::NoSuchTrack(track))?
                    .insert_clip(index, *clip);
                Ok(Undo(Cmd::RemoveClip { clip: id }))
            }

            Cmd::RemoveTrack { track } => {
                let (index, removed) = self
                    .remove_track(track)
                    .ok_or(EditError::NoSuchTrack(track))?;
                Ok(Undo(Cmd::RestoreTrack {
                    index,
                    track: Box::new(removed),
                }))
            }

            Cmd::RestoreTrack { index, track } => {
                let id = track.id();
                self.insert_track(index, *track);
                Ok(Undo(Cmd::RemoveTrack { track: id }))
            }

            Cmd::SetTimebase { timebase } => {
                // A rate of zero would divide by zero at every conversion, and a
                // negative one would run the timeline backwards.
                if !timebase.is_a_rate() {
                    return Err(EditError::BadTimebase {
                        timebase,
                        kept: self.timebase(),
                    });
                }
                let before = self.timebase();
                self.set_timebase(timebase);
                Ok(Undo(Cmd::SetTimebase { timebase: before }))
            }

            Cmd::Batch(commands) => {
                let mut inverses = Vec::with_capacity(commands.len());
                for command in commands {
                    // A batch that fails halfway would leave the document torn.
                    // Reverse what already ran, then report the error.
                    match self.apply(command) {
                        Ok(Undo(inverse)) => inverses.push(inverse),
                        Err(error) => {
                            for inverse in inverses.into_iter().rev() {
                                let _ = self.apply(inverse);
                            }
                            return Err(error);
                        }
                    }
                }
                inverses.reverse();
                Ok(Undo(Cmd::Batch(inverses)))
            }
        }
    }

    /// The command that raises the grid to fit a source, or `None`.
    ///
    /// 🔑 **It returns a command and changes nothing.** A caller that just
    /// probed a file is not a second way into the document. It reads, it gets a
    /// command, and it sends that command through [`Document::apply`] like
    /// everybody else.
    ///
    /// The rule is decision `D2`: the grid follows the FASTEST source, rounded
    /// to a standard rate. **It never goes down**, because removing one fast
    /// clip must not move every other clip on the timeline.
    ///
    /// Pass the rate a probe MEASURED, never the one a container declares.
    /// `vedit_media::MediaInfo::measured_frame_rate` is that number.
    ///
    /// It answers `None` three ways, and none of them is an error:
    ///
    /// - the measured rate is not plausible, so a container is lying;
    /// - it rounds to the rate the project already carries;
    /// - it is slower than the grid.
    #[must_use]
    pub fn raise_timebase_to(&self, measured: Rational) -> Option<Cmd> {
        // 🔴 The guard runs BEFORE the rounding, not after. A declared 90000
        // rounds to 60, and a project that jumped to 60 because a phone lied
        // would look like a decision somebody made.
        if !measured.is_plausible_rate() {
            return None;
        }
        let wanted = measured.nearest_standard();
        wanted
            .faster_than(self.timebase())
            .then_some(Cmd::SetTimebase { timebase: wanted })
    }

    /// Cut a clip in two. The left half keeps the id.
    fn split(&mut self, clip: ClipId, at: Ticks) -> Result<Undo, EditError> {
        let (_, target) = self.clip(clip).ok_or(EditError::NoSuchClip(clip))?;
        let (start, end) = (target.start(), target.end());
        if at <= start || at >= end {
            return Err(EditError::SplitOutside {
                clip,
                at,
                start,
                end,
            });
        }
        let (source_in, source_out) = target.range().ok_or(EditError::NotAMediaClip(clip))?;
        let cut = source_in + (at - start);

        let right_id = self.mint_clip_id();
        let track = self
            .track_of_clip(clip)
            .ok_or(EditError::NoSuchClip(clip))?;

        let mut right = {
            let left = self.clip(clip).ok_or(EditError::NoSuchClip(clip))?.1;
            left.cloned_with_id(right_id)
        };
        right.set_range(cut, source_out);
        right.set_start(at);

        let index = self
            .track(track)
            .and_then(|t| t.index_of(clip))
            .ok_or(EditError::NoSuchClip(clip))?;
        self.track_mut(track)
            .ok_or(EditError::NoSuchTrack(track))?
            .insert_clip(index + 1, right);

        self.clip_mut(clip)
            .ok_or(EditError::NoSuchClip(clip))?
            .set_range(source_in, cut);

        // Reverse in this order: take the right half off, then give the left
        // half its range back. The other order would leave a gap for one step.
        Ok(Undo(Cmd::Batch(vec![
            Cmd::RemoveClip { clip: right_id },
            Cmd::TrimClip {
                clip,
                source_in,
                source_out,
            },
        ])))
    }
}

/// The history of a session.
///
/// It holds inverse commands only. Nothing here knows what the original command
/// was: undoing an undo produces the redo, through the same `apply`.
#[derive(Clone, Default, Debug)]
pub struct UndoStack {
    undo: Vec<Undo>,
    redo: Vec<Undo>,
}

impl UndoStack {
    /// An empty history.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record the inverse that `Document::apply` returned.
    ///
    /// A new command clears the redo branch, the way every editor behaves.
    pub fn push(&mut self, undo: Undo) {
        self.undo.push(undo);
        self.redo.clear();
    }

    /// Step back. Returns `Ok(false)` when there is nothing to undo.
    ///
    /// # Errors
    ///
    /// Returns [`EditError`] when the document no longer matches the history.
    /// The step stays on the stack in that case.
    pub fn undo(&mut self, document: &mut Document) -> Result<bool, EditError> {
        let Some(step) = self.undo.pop() else {
            return Ok(false);
        };
        match document.apply(step.0.clone()) {
            Ok(inverse) => {
                self.redo.push(inverse);
                Ok(true)
            }
            Err(error) => {
                self.undo.push(step);
                Err(error)
            }
        }
    }

    /// Step forward. Returns `Ok(false)` when there is nothing to redo.
    ///
    /// # Errors
    ///
    /// Returns [`EditError`] when the document no longer matches the history.
    pub fn redo(&mut self, document: &mut Document) -> Result<bool, EditError> {
        let Some(step) = self.redo.pop() else {
            return Ok(false);
        };
        match document.apply(step.0.clone()) {
            Ok(inverse) => {
                self.undo.push(inverse);
                Ok(true)
            }
            Err(error) => {
                self.redo.push(step);
                Err(error)
            }
        }
    }

    /// Forget everything. A load of a project calls this.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    /// How many steps back the history holds.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.undo.len()
    }

    /// How many steps forward the history holds.
    #[must_use]
    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edl::Aspect;
    use crate::time::Rational;

    /// A deterministic generator. The crate depends on three libraries and
    /// `rand` is not one of them, and a fixed seed is better for a test anyway:
    /// a failure repeats.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, limit: usize) -> usize {
            if limit == 0 {
                0
            } else {
                usize::try_from(self.next() % limit as u64).unwrap_or(0)
            }
        }

        fn ticks(&mut self, limit: i64) -> Ticks {
            Ticks(i64::try_from(self.next() % limit.unsigned_abs()).unwrap_or(0))
        }
    }

    fn a_project() -> Document {
        let mut doc = Document::new(Rational::FPS_29_97);
        doc.apply(Cmd::AddTrack {
            name: "V1".to_owned(),
            kind: TrackKind::Video,
        })
        .expect("the track must be added");
        let video = doc_last_track(&doc);
        for index in 0..3 {
            doc.apply(Cmd::AddClip {
                track: video,
                source: PathBuf::from(format!("footage/take-{index:02}.mp4")),
                at: Ticks::from_secs(index * 10),
                source_in: Ticks::ZERO,
                source_out: Ticks::from_secs(8),
            })
            .expect("the clip must be added");
        }
        doc
    }

    fn doc_last_track(doc: &Document) -> TrackId {
        doc.tracks().last().expect("a track must exist").id()
    }

    fn clip_ids(doc: &Document) -> Vec<ClipId> {
        doc.tracks()
            .iter()
            .flat_map(|t| t.clips().iter().map(Clip::id))
            .collect()
    }

    /// Build one command against whatever the document holds right now.
    fn a_command(rng: &mut Rng, doc: &Document) -> Cmd {
        let clips = clip_ids(doc);
        let tracks: Vec<TrackId> = doc.tracks().iter().map(crate::edl::Track::id).collect();
        let clip = clips.get(rng.below(clips.len().max(1))).copied();
        let track = tracks
            .get(rng.below(tracks.len().max(1)))
            .copied()
            .unwrap_or_else(|| doc_last_track(doc));

        match rng.below(11) {
            0 => Cmd::AddClip {
                track,
                source: PathBuf::from("footage/extra.mp4"),
                at: rng.ticks(900_000),
                source_in: Ticks::ZERO,
                source_out: Ticks::from_secs(5),
            },
            1 => match clip {
                Some(clip) => Cmd::TrimClip {
                    clip,
                    source_in: Ticks::ZERO,
                    source_out: rng.ticks(600_000) + Ticks(1),
                },
                None => Cmd::Batch(Vec::new()),
            },
            2 => match clip {
                Some(clip) => Cmd::SplitClip {
                    clip,
                    at: rng.ticks(900_000),
                },
                None => Cmd::Batch(Vec::new()),
            },
            3 => Cmd::AddText {
                track,
                text: "a caption".to_owned(),
                at: rng.ticks(900_000),
                duration: Ticks::from_secs(2),
                style: TextStyle::default(),
            },
            4 => match clip {
                Some(clip) => Cmd::SetKeyframe {
                    clip,
                    prop: [Prop::X, Prop::Y, Prop::Scale, Prop::Opacity][rng.below(4)],
                    at: rng.ticks(200_000),
                    value: Value::Number(0.25),
                    ease: Ease::Linear,
                },
                None => Cmd::Batch(Vec::new()),
            },
            5 => match clip {
                Some(clip) => Cmd::MoveClip {
                    clip,
                    to: rng.ticks(900_000),
                },
                None => Cmd::Batch(Vec::new()),
            },
            6 => match clip {
                Some(clip) => Cmd::SetTransform {
                    clip,
                    aspect: if rng.below(2) == 0 {
                        None
                    } else {
                        Some(Aspect::Portrait)
                    },
                    transform: Some(Transform::new(0.4, 0.6, 1.5, 10.0, 0.9)),
                },
                None => Cmd::Batch(Vec::new()),
            },
            7 => match clip {
                Some(clip) => Cmd::RemoveClip { clip },
                None => Cmd::Batch(Vec::new()),
            },
            9 => match clip {
                Some(clip) => Cmd::SetCrop {
                    clip,
                    aspect: if rng.below(2) == 0 {
                        None
                    } else {
                        Some(Aspect::Portrait)
                    },
                    // 🔴 Two of these four are INVALID on purpose. A refusal must
                    // leave the clip alone, and the fuzz asserts that below.
                    crop: [
                        Crop::new(0.25, 0.0, 0.5, 1.0),
                        Crop::new(0.0, 0.0, 1.0, 1.0),
                        Crop::new(0.5, 0.5, 0.9, 0.9),
                        Crop::new(0.0, 0.0, 0.0, 0.5),
                    ][rng.below(4)],
                },
                None => Cmd::Batch(Vec::new()),
            },
            8 => Cmd::SetTimebase {
                // 🔴 A rate the generator can also get WRONG. Zero must be
                // refused, and the refusal must leave the grid alone.
                timebase: [
                    Rational::FPS_24,
                    Rational::FPS_60,
                    Rational::of(0, 1),
                    Rational::FPS_25,
                ][rng.below(4)],
            },
            _ => Cmd::AddTrack {
                name: "A1".to_owned(),
                kind: TrackKind::Audio,
            },
        }
    }

    /// 🔑 The `Done when` of TASK-0105.
    ///
    /// The id counter is left out of the comparison ON PURPOSE. It only ever
    /// goes up, and that is the point: an id that came back after an undo would
    /// alias a stale reference held by the UI or by an MCP client. The test
    /// asserts that separately.
    #[test]
    fn one_hundred_random_sequences_undo_back_to_the_start() {
        // 🔴 A run where every command failed would pass this test in silence.
        // These counters make the test able to go red for the right reason.
        let mut applied = 0_usize;
        let mut rejected = 0_usize;
        let mut sequences_that_changed_something = 0_usize;

        for seed in 1..=100_u64 {
            let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let start = a_project();
            let mut doc = start.clone();

            let mut history = Vec::new();
            let length = 3 + rng.below(12);
            for _ in 0..length {
                let cmd = a_command(&mut rng, &doc);
                // A command that fails must leave the document alone, so a
                // rejected command simply does not join the history.
                let before = doc.tracks().to_vec();
                let grid_before = doc.timebase();
                match doc.apply(cmd) {
                    Ok(undo) => {
                        applied += 1;
                        history.push(undo);
                    }
                    Err(_) => {
                        rejected += 1;
                        assert_eq!(
                            doc.tracks(),
                            before.as_slice(),
                            "seed {seed}: a failed command changed the document"
                        );
                        assert_eq!(
                            doc.timebase(),
                            grid_before,
                            "seed {seed}: a failed command changed the grid"
                        );
                    }
                }
            }

            if doc.tracks() != start.tracks() {
                sequences_that_changed_something += 1;
            }

            for undo in history.into_iter().rev() {
                doc.apply(undo.0)
                    .unwrap_or_else(|e| panic!("seed {seed}: an undo failed: {e}"));
            }

            assert_eq!(
                doc.tracks(),
                start.tracks(),
                "seed {seed}: the project did not return to its start"
            );
            assert_eq!(doc.timebase(), start.timebase(), "seed {seed}");
        }

        assert!(
            applied > 400,
            "only {applied} commands ran and {rejected} were rejected. \
             The test would pass on an empty run, so it must show that it did work"
        );
        assert!(
            sequences_that_changed_something > 90,
            "only {sequences_that_changed_something} of 100 sequences changed the project. \
             Undo cannot be measured on a project that never moved"
        );
        assert!(
            rejected > 0,
            "no command was rejected in 100 sequences. The error paths went untested"
        );
    }

    #[test]
    fn the_id_counter_never_goes_backwards_after_an_undo() {
        let mut doc = a_project();
        let undo = doc
            .apply(Cmd::AddClip {
                track: doc_last_track(&doc),
                source: PathBuf::from("footage/extra.mp4"),
                at: Ticks::ZERO,
                source_in: Ticks::ZERO,
                source_out: Ticks::from_secs(1),
            })
            .expect("the clip must be added");
        let minted = clip_ids(&doc).last().copied().expect("a clip exists");
        doc.apply(undo.0).expect("the undo must run");

        // Add another clip. It must NOT reuse the id that undo took away.
        doc.apply(Cmd::AddClip {
            track: doc_last_track(&doc),
            source: PathBuf::from("footage/other.mp4"),
            at: Ticks::ZERO,
            source_in: Ticks::ZERO,
            source_out: Ticks::from_secs(1),
        })
        .expect("the clip must be added");
        let next = clip_ids(&doc).last().copied().expect("a clip exists");
        assert_ne!(minted, next, "an undone id came back and can alias");
    }

    #[test]
    fn a_split_cuts_the_source_at_the_right_tick_and_undoes_in_one_step() {
        let mut doc = a_project();
        let first = clip_ids(&doc)[0];
        let before = doc.clip(first).expect("the clip exists").1.clone();

        let undo = doc
            .apply(Cmd::SplitClip {
                clip: first,
                at: Ticks::from_secs(3),
            })
            .expect("the split must run");

        assert_eq!(doc.clip_count(), 4, "the split must add one clip");
        let left = doc.clip(first).expect("the left half stays").1;
        assert_eq!(left.start(), before.start());
        assert_eq!(left.duration(), Ticks::from_secs(3));
        let right = doc.tracks()[0].clips()[1].clone();
        assert_eq!(right.start(), Ticks::from_secs(3));
        assert_eq!(right.duration(), Ticks::from_secs(5));
        // No frame is lost or repeated at the cut.
        assert_eq!(left.end(), right.start());

        doc.apply(undo.0).expect("the undo must run");
        assert_eq!(doc.clip_count(), 3);
        assert_eq!(doc.clip(first).expect("the clip is back").1, &before);
    }

    /// 🔴 The `Done when` of TASK-0205, as a property instead of a glance.
    ///
    /// A cut hands the tick at the cut point from the left half to the right one.
    /// If the two halves disagree about where that tick sits inside the file, the
    /// picture jumps every time the user cuts.
    #[test]
    fn a_split_never_moves_the_frame_under_any_tick() {
        for cut_second in 1..8_i64 {
            let mut doc = a_project();
            let first = clip_ids(&doc)[0];
            let at = Ticks::from_secs(cut_second);

            // Where every tick of the clip pointed BEFORE the cut.
            let before: Vec<(Ticks, Option<Ticks>)> = (0..8)
                .map(|second| {
                    let t = Ticks::from_secs(second);
                    (t, doc.clip(first).and_then(|(_, c)| c.source_position(t)))
                })
                .collect();

            doc.apply(Cmd::SplitClip { clip: first, at })
                .expect("the split must run");

            for (t, was) in before {
                // After the cut, whichever half now owns the tick must answer the
                // same. The clip id may change; the frame may not.
                let now = doc
                    .tracks()
                    .iter()
                    .flat_map(vedit_track_clips)
                    .find_map(|clip| clip.source_position(t));
                assert_eq!(
                    now, was,
                    "cutting at {cut_second}s moved the frame under {t:?}"
                );
            }
        }
    }

    fn vedit_track_clips(track: &crate::edl::Track) -> &[Clip] {
        track.clips()
    }

    #[test]
    fn a_split_outside_the_clip_reports_where_the_clip_is() {
        let mut doc = a_project();
        let first = clip_ids(&doc)[0];
        let error = doc
            .apply(Cmd::SplitClip {
                clip: first,
                at: Ticks::from_secs(90),
            })
            .expect_err("a split outside the clip must fail");
        match error {
            EditError::SplitOutside {
                clip, start, end, ..
            } => {
                assert_eq!(clip, first);
                assert_eq!(start, Ticks::ZERO);
                assert_eq!(end, Ticks::from_secs(8));
            }
            other => panic!("the wrong error came back: {other}"),
        }
        assert_eq!(doc.clip_count(), 3, "a failed split must change nothing");
    }

    #[test]
    fn bad_input_reports_an_error_and_never_panics() {
        let mut doc = a_project();
        let ghost_track = TrackId::for_test(9_999);
        let ghost_clip = ClipId::for_test(9_999);

        let errors = [
            doc.apply(Cmd::AddClip {
                track: ghost_track,
                source: PathBuf::from("x.mp4"),
                at: Ticks::ZERO,
                source_in: Ticks::ZERO,
                source_out: Ticks::from_secs(1),
            }),
            doc.apply(Cmd::TrimClip {
                clip: ghost_clip,
                source_in: Ticks::ZERO,
                source_out: Ticks::from_secs(1),
            }),
            doc.apply(Cmd::AddClip {
                track: doc_last_track(&doc),
                source: PathBuf::from("x.mp4"),
                at: Ticks::ZERO,
                source_in: Ticks::from_secs(5),
                source_out: Ticks::from_secs(2),
            }),
            doc.apply(Cmd::RemoveClip { clip: ghost_clip }),
        ];
        for error in errors {
            assert!(error.is_err(), "bad input must report an error");
        }
        assert_eq!(doc.clip_count(), 3, "no failed command may change anything");
    }

    /// A keyframe is stored and it drives nothing yet. That is correct for this
    /// sprint, and it must be stated, or somebody will read the empty draw path
    /// as a bug.
    #[test]
    fn a_keyframe_is_stored_and_changes_no_framing() {
        let mut doc = a_project();
        let clip = clip_ids(&doc)[0];
        let framing_before = doc.clip(clip).expect("the clip exists").1.transform();

        let undo = doc
            .apply(Cmd::SetKeyframe {
                clip,
                prop: Prop::Scale,
                at: Ticks::from_secs(1),
                value: Value::Number(2.0),
                ease: Ease::InOut,
            })
            .expect("the keyframe must be stored");

        let stored = doc.clip(clip).expect("the clip exists").1;
        assert_eq!(stored.keyframes().len(), 1);
        assert_eq!(
            stored
                .keyframe(Prop::Scale, Ticks::from_secs(1))
                .map(|k| k.value),
            Some(Value::Number(2.0))
        );
        assert_eq!(
            stored.transform(),
            framing_before,
            "a keyframe must not move the clip until the renderer reads it"
        );
        assert_eq!(stored.transform_for(Aspect::Portrait), framing_before);

        doc.apply(undo.0).expect("the undo must run");
        assert_eq!(
            doc.clip(clip).expect("the clip exists").1.keyframes().len(),
            0
        );
    }

    #[test]
    fn writing_a_keyframe_twice_undoes_to_the_first_value() {
        let mut doc = a_project();
        let clip = clip_ids(&doc)[0];
        let at = Ticks::from_secs(1);
        doc.apply(Cmd::SetKeyframe {
            clip,
            prop: Prop::Opacity,
            at,
            value: Value::Number(0.25),
            ease: Ease::Linear,
        })
        .expect("the first write must run");
        let undo = doc
            .apply(Cmd::SetKeyframe {
                clip,
                prop: Prop::Opacity,
                at,
                value: Value::Number(0.75),
                ease: Ease::Out,
            })
            .expect("the second write must run");

        doc.apply(undo.0).expect("the undo must run");
        let back = doc
            .clip(clip)
            .expect("the clip exists")
            .1
            .keyframe(Prop::Opacity, at)
            .expect("the keyframe stays");
        assert_eq!(back.value, Value::Number(0.25));
        assert_eq!(back.ease, Ease::Linear, "the ease must come back too");
    }

    #[test]
    fn text_is_stored_with_a_size_that_carries_no_pixels() {
        let mut doc = a_project();
        let track = doc_last_track(&doc);
        doc.apply(Cmd::AddText {
            track,
            text: "SUBSCRIBE".to_owned(),
            at: Ticks::from_secs(1),
            duration: Ticks::from_secs(3),
            style: TextStyle::default(),
        })
        .expect("the text must be added");

        let added = doc.tracks()[0].clips().last().expect("the clip exists");
        assert_eq!(added.text(), Some("SUBSCRIBE"));
        assert_eq!(added.duration(), Ticks::from_secs(3));
        assert_eq!(added.path(), None);
        match added.source() {
            ClipSource::Text { style, .. } => {
                assert!(
                    style.size > 0.0 && style.size < 1.0,
                    "a fraction, not a size"
                );
            }
            other => panic!("the wrong source came back: {other:?}"),
        }
    }

    #[test]
    fn the_undo_stack_walks_back_and_forward_through_apply() {
        let mut doc = a_project();
        let mut history = UndoStack::new();
        let track = doc_last_track(&doc);

        for index in 0..3 {
            let undo = doc
                .apply(Cmd::AddClip {
                    track,
                    source: PathBuf::from(format!("footage/new-{index}.mp4")),
                    at: Ticks::from_secs(60 + index),
                    source_in: Ticks::ZERO,
                    source_out: Ticks::from_secs(1),
                })
                .expect("the clip must be added");
            history.push(undo);
        }
        assert_eq!(doc.clip_count(), 6);
        assert_eq!(history.depth(), 3);

        assert!(history.undo(&mut doc).expect("undo runs"));
        assert!(history.undo(&mut doc).expect("undo runs"));
        assert_eq!(doc.clip_count(), 4);
        assert_eq!(history.redo_depth(), 2);

        assert!(history.redo(&mut doc).expect("redo runs"));
        assert_eq!(doc.clip_count(), 5);

        // A new command cuts the redo branch, the way every editor behaves.
        let undo = doc
            .apply(Cmd::MoveClip {
                clip: clip_ids(&doc)[0],
                to: Ticks::from_secs(30),
            })
            .expect("the move must run");
        history.push(undo);
        assert_eq!(history.redo_depth(), 0);
        assert!(!history.redo(&mut doc).expect("redo reports nothing to do"));

        while history.undo(&mut doc).expect("undo runs") {}
        assert_eq!(doc.clip_count(), 3, "the whole session unwinds");
    }

    #[test]
    fn a_batch_that_fails_halfway_leaves_the_document_alone() {
        let mut doc = a_project();
        let track = doc_last_track(&doc);
        let before = doc.tracks().to_vec();

        let error = doc
            .apply(Cmd::Batch(vec![
                Cmd::AddClip {
                    track,
                    source: PathBuf::from("footage/good.mp4"),
                    at: Ticks::ZERO,
                    source_in: Ticks::ZERO,
                    source_out: Ticks::from_secs(1),
                },
                Cmd::TrimClip {
                    clip: ClipId::for_test(9_999),
                    source_in: Ticks::ZERO,
                    source_out: Ticks::from_secs(1),
                },
            ]))
            .expect_err("the batch must fail");

        assert!(matches!(error, EditError::NoSuchClip(_)));
        assert_eq!(
            doc.tracks(),
            before.as_slice(),
            "a torn batch is worse than a rejected one"
        );
    }

    #[test]
    fn a_command_survives_a_round_trip_through_json() {
        let cmd = Cmd::SetKeyframe {
            clip: ClipId::for_test(9_999),
            prop: Prop::Scale,
            at: Ticks::from_secs(2),
            value: Value::Number(1.5),
            ease: Ease::InOut,
        };
        let json = serde_json::to_string(&cmd).expect("a command must serialize");
        let back: Cmd = serde_json::from_str(&json).expect("a command must deserialize");
        assert_eq!(back, cmd, "the autosave log depends on this round trip");
    }

    // ---- TASK-0402. The grid follows the fastest source. ----

    /// Apply the command a source asks for, and report the grid.
    ///
    /// It runs through the bus, so a test cannot pass by writing a field.
    fn import(doc: &mut Document, measured: Rational) -> Rational {
        if let Some(cmd) = doc.raise_timebase_to(measured) {
            doc.apply(cmd).expect("the grid command must run");
        }
        doc.timebase()
    }

    /// 🔑 The first `Done when` of TASK-0402.
    #[test]
    fn a_sixty_fps_source_raises_a_thirty_fps_project() {
        let mut doc = Document::new(Rational::FPS_30);
        assert_eq!(import(&mut doc, Rational::FPS_60), Rational::FPS_60);
    }

    /// 🔴 The rule that stops a timeline from moving under the user. Removing a
    /// fast clip must not drag every other clip onto a coarser grid.
    #[test]
    fn a_slower_source_never_lowers_the_grid() {
        let mut doc = Document::new(Rational::FPS_30);
        import(&mut doc, Rational::FPS_60);
        assert_eq!(import(&mut doc, Rational::FPS_30), Rational::FPS_60);
        assert_eq!(import(&mut doc, Rational::FPS_24), Rational::FPS_60);
        assert!(
            doc.raise_timebase_to(Rational::FPS_24).is_none(),
            "a slower source must ask for no command at all"
        );
    }

    /// 🔴 The phone capture. It declares 90000 fps and the probe MEASURES 30.
    ///
    /// Two numbers, two guards. The measured rate leaves the grid at 30, and the
    /// declared one is refused outright instead of rounding up to 60.
    #[test]
    fn the_phone_capture_leaves_the_grid_at_thirty() {
        let mut doc = Document::new(Rational::FPS_30);
        // What `MediaInfo::measured_frame_rate` hands back for that file.
        assert_eq!(import(&mut doc, Rational::FPS_30), Rational::FPS_30);
        // What the container declares. It must not reach the grid at all.
        let declared = Rational::of(90_000, 1);
        assert!(
            doc.raise_timebase_to(declared).is_none(),
            "a declared 90000 fps must be refused, not rounded to 60"
        );
        assert_eq!(import(&mut doc, declared), Rational::FPS_30);
    }

    /// 🔑 The fourth `Done when`. Undo restores the rate that was there.
    #[test]
    fn the_undo_of_the_grid_restores_the_rate_before_it() {
        let mut doc = Document::new(Rational::FPS_25);
        let undo = doc
            .apply(Cmd::SetTimebase {
                timebase: Rational::FPS_60,
            })
            .expect("the grid command must run");
        assert_eq!(doc.timebase(), Rational::FPS_60);
        doc.apply(undo.0).expect("the undo must run");
        assert_eq!(doc.timebase(), Rational::FPS_25, "undo lost the old grid");
    }

    /// A rate of zero would divide by zero at every conversion.
    #[test]
    fn a_rate_of_zero_is_refused_and_the_grid_stays() {
        let mut doc = Document::new(Rational::FPS_30);
        let error = doc
            .apply(Cmd::SetTimebase {
                timebase: Rational::of(0, 1),
            })
            .expect_err("a rate of zero must be refused");
        assert!(matches!(error, EditError::BadTimebase { .. }));
        assert_eq!(
            doc.timebase(),
            Rational::FPS_30,
            "a refusal changed the grid"
        );
    }

    /// 🔴 The grid takes a standard rate, never a broadcast fraction.
    ///
    /// A 29.97 source edits on a 30 grid. The export still writes 30000/1001
    /// when the user picks it: the two rates are different numbers.
    #[test]
    fn a_broadcast_rate_rounds_onto_the_standard_grid() {
        assert_eq!(Rational::FPS_29_97.nearest_standard(), Rational::FPS_30);
        assert_eq!(Rational::FPS_23_976.nearest_standard(), Rational::FPS_24);
        assert_eq!(Rational::FPS_59_94.nearest_standard(), Rational::FPS_60);
        for rate in Rational::STANDARD_RATES {
            assert_eq!(rate.nearest_standard(), rate, "{rate} moved off itself");
        }
    }

    /// Every rate the grid can take divides 90000 with no remainder.
    ///
    /// That is the whole reason the list has five entries and not fifty. A cut
    /// lands on a tick, and it stays on that tick when the grid changes.
    #[test]
    fn every_standard_rate_lands_on_a_whole_tick() {
        for rate in Rational::STANDARD_RATES {
            assert_eq!(
                crate::time::TICKS_PER_SECOND * rate.den % rate.num,
                0,
                "{rate} does not divide 90000"
            );
        }
    }

    // ---- TASK-0501. The clip says which part of the source it shows. ----

    /// Build a project with one media clip, and hand back its id.
    fn a_clip() -> (Document, ClipId) {
        let doc = a_project();
        let id = doc.tracks()[0].clips()[0].id();
        (doc, id)
    }

    /// 🔑 A clip with no crop shows the whole frame, and writes nothing.
    #[test]
    fn a_clip_with_no_crop_shows_the_whole_frame() {
        let (doc, id) = a_clip();
        let (_, clip) = doc.clip(id).expect("the clip must be there");
        assert_eq!(clip.crop(), Crop::WHOLE);
        assert_eq!(clip.crop_for(Aspect::Portrait), Crop::WHOLE);
        assert_eq!(clip.crop_override_for(Aspect::Portrait), None);
        assert!(clip.crop().is_whole());
        assert_eq!(clip.cropped_aspects().count(), 0);
    }

    /// The tall cut frames the source differently, and the wide cut does not move.
    #[test]
    fn an_override_changes_one_aspect_and_leaves_the_other() {
        let (mut doc, id) = a_clip();
        let tall = Crop::new(0.3, 0.0, 0.4, 1.0).expect("a valid crop");
        doc.apply(Cmd::SetCrop {
            clip: id,
            aspect: Some(Aspect::Portrait),
            crop: Some(tall),
        })
        .expect("the crop must be set");

        let (_, clip) = doc.clip(id).expect("the clip must be there");
        assert_eq!(clip.crop_for(Aspect::Portrait), tall);
        assert_eq!(
            clip.crop_for(Aspect::Landscape),
            Crop::WHOLE,
            "the wide cut moved when only the tall one was set"
        );
    }

    /// 🔴 The `Done when` of TASK-0501: the inverse restores what was there.
    #[test]
    fn the_undo_of_a_crop_restores_what_was_there() {
        let (mut doc, id) = a_clip();
        let first = Crop::new(0.1, 0.1, 0.5, 0.5).expect("a valid crop");
        let second = Crop::new(0.0, 0.25, 1.0, 0.5).expect("a valid crop");

        let undo_first = doc
            .apply(Cmd::SetCrop {
                clip: id,
                aspect: None,
                crop: Some(first),
            })
            .expect("the first crop must be set");
        let undo_second = doc
            .apply(Cmd::SetCrop {
                clip: id,
                aspect: None,
                crop: Some(second),
            })
            .expect("the second crop must be set");

        doc.apply(undo_second.0).expect("the undo must run");
        assert_eq!(doc.clip(id).expect("the clip").1.crop(), first);
        doc.apply(undo_first.0).expect("the undo must run");
        assert_eq!(doc.clip(id).expect("the clip").1.crop(), Crop::WHOLE);
    }

    /// Undoing an override must REMOVE it, not write the base crop into it.
    #[test]
    fn the_undo_of_an_override_removes_it_instead_of_freezing_it() {
        let (mut doc, id) = a_clip();
        let tall = Crop::new(0.3, 0.0, 0.4, 1.0).expect("a valid crop");
        let undo = doc
            .apply(Cmd::SetCrop {
                clip: id,
                aspect: Some(Aspect::Portrait),
                crop: Some(tall),
            })
            .expect("the crop must be set");
        doc.apply(undo.0).expect("the undo must run");

        let (_, clip) = doc.clip(id).expect("the clip must be there");
        assert_eq!(
            clip.crop_override_for(Aspect::Portrait),
            None,
            "the override survived its own undo, so the clip stopped following \
             the base crop"
        );
        assert_eq!(clip.cropped_aspects().count(), 0);
    }

    /// A rectangle with no area and one that leaves the source are both refused.
    #[test]
    fn a_crop_that_names_no_region_is_refused_and_the_clip_stays() {
        let (mut doc, id) = a_clip();
        // The constructor refuses them.
        assert_eq!(Crop::new(0.0, 0.0, 0.0, 0.5), None, "no width");
        assert_eq!(Crop::new(0.0, 0.0, 0.5, 0.0), None, "no height");
        assert_eq!(Crop::new(0.6, 0.0, 0.5, 1.0), None, "past the right edge");
        assert_eq!(Crop::new(0.0, 0.6, 1.0, 0.5), None, "past the bottom edge");
        assert_eq!(Crop::new(-0.1, 0.0, 0.5, 0.5), None, "before the left edge");
        assert_eq!(Crop::new(0.0, 0.0, f32::NAN, 0.5), None, "not a number");

        // 🔴 And `apply` refuses one that `serde` could have built by hand, since
        // a command arrives from a log or from an MCP client.
        let smuggled: Crop = serde_json::from_str(r#"{"x":0.0,"y":0.0,"width":2.0,"height":1.0}"#)
            .expect("serde writes the fields without asking the constructor");
        let error = doc
            .apply(Cmd::SetCrop {
                clip: id,
                aspect: None,
                crop: Some(smuggled),
            })
            .expect_err("a crop wider than its source must be refused");
        assert!(matches!(error, EditError::BadCrop { .. }));
        assert_eq!(
            doc.clip(id).expect("the clip").1.crop(),
            Crop::WHOLE,
            "a refused crop changed the clip"
        );
    }

    /// A text clip carries no source, so it has nothing to cut.
    #[test]
    fn a_text_clip_cannot_be_cropped() {
        let mut doc = a_project();
        let track = doc.tracks()[0].id();
        doc.apply(Cmd::AddText {
            track,
            text: "a caption".to_owned(),
            at: Ticks::from_secs(40),
            duration: Ticks::from_secs(2),
            style: TextStyle::default(),
        })
        .expect("the text must be added");
        let text = doc.tracks()[0]
            .clips()
            .iter()
            .find(|c| c.text().is_some())
            .expect("the text clip must be there")
            .id();

        let error = doc
            .apply(Cmd::SetCrop {
                clip: text,
                aspect: None,
                crop: Crop::new(0.0, 0.0, 0.5, 0.5),
            })
            .expect_err("a text clip must refuse a crop");
        assert!(matches!(error, EditError::NotAMediaClip(_)));
    }

    /// The whole frame is not written to the file, so an old project reads back
    /// exactly as it was.
    #[test]
    fn a_crop_of_the_whole_frame_leaves_no_trace_in_the_json() {
        let (mut doc, id) = a_clip();
        let plain = serde_json::to_string(&doc).expect("the document must serialize");
        assert!(
            !plain.contains("crop"),
            "an untouched clip wrote a crop into the file"
        );

        doc.apply(Cmd::SetCrop {
            clip: id,
            aspect: None,
            crop: Crop::new(0.25, 0.0, 0.5, 1.0),
        })
        .expect("the crop must be set");
        let cut = serde_json::to_string(&doc).expect("the document must serialize");
        assert!(cut.contains("crop"), "a real crop was not written");

        let back: Document = serde_json::from_str(&cut).expect("it must load again");
        assert_eq!(back, doc, "the project changed across a save and a load");
        assert_eq!(
            back.clip(id).expect("the clip").1.crop(),
            Crop::new(0.25, 0.0, 0.5, 1.0).expect("a valid crop")
        );
    }

    /// The shape of what a crop keeps, which `TASK-0502` needs to fit it.
    #[test]
    fn the_crop_reports_the_shape_of_what_it_keeps() {
        // The middle half of a 1920x1080 frame is 960x1080, which is taller than
        // it is wide. That is the vertical camera of EP-05, from a wide source.
        let middle = Crop::new(0.25, 0.0, 0.5, 1.0).expect("a valid crop");
        let ratio = middle.aspect_of((1920, 1080)).expect("a real size");
        assert!((ratio - 960.0 / 1080.0).abs() < 1e-6, "got {ratio}");
        assert_eq!(middle.right(), 0.75);
        assert_eq!(middle.bottom(), 1.0);
        assert_eq!(Crop::WHOLE.aspect_of((0, 1080)), None);
    }

    /// The bus is still the only way in: the command a source asks for is a
    /// command, and a document that answers `None` needs no command at all.
    #[test]
    fn a_source_at_the_grid_asks_for_nothing() {
        let doc = Document::new(Rational::FPS_30);
        assert!(doc.raise_timebase_to(Rational::FPS_30).is_none());
        assert!(doc.raise_timebase_to(Rational::FPS_29_97).is_none());
        assert!(doc.raise_timebase_to(Rational::of(0, 1)).is_none());
        assert!(doc.raise_timebase_to(Rational::of(-30, 1)).is_none());
    }
}
