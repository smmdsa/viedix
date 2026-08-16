//! The edit decision list: tracks, clips, and how a clip sits on the canvas.
//!
//! # The canvas is not in here
//!
//! No type in this module holds a pixel width or a pixel height. A clip states
//! WHERE it sits as a fraction of the canvas, and the renderer turns that into
//! pixels for the canvas it was asked for.
//!
//! **That is what lets one project export to 16:9 and to 9:16.** A clip placed
//! at 1440 pixels means nothing on a 1080 pixel wide canvas, and a project full
//! of pixel positions needs a second edit for the second aspect.
//!
//! A clip that needs a different framing in the vertical cut carries a per-aspect
//! override. See [`Clip::transform_for`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::time::{Rational, Ticks};

/// The id of a track. It never accepts a [`ClipId`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrackId(u64);

/// The id of a clip. It never accepts a [`TrackId`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClipId(u64);

/// The shape of the output, and nothing about its size.
///
/// The renderer takes an `Aspect` and a pixel size. The document takes the
/// `Aspect` alone, so the same project fills a phone and a monitor.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum Aspect {
    /// 16:9. The wide cut, for a monitor and for a trailer.
    Landscape,
    /// 9:16. The tall cut, for a phone and for short content.
    Portrait,
}

impl Aspect {
    /// Width over height, exactly.
    #[must_use]
    pub const fn ratio(self) -> Rational {
        match self {
            Self::Landscape => Rational::of(16, 9),
            Self::Portrait => Rational::of(9, 16),
        }
    }

    /// Both aspects, in the order the export panel shows them.
    pub const ALL: [Self; 2] = [Self::Landscape, Self::Portrait];
}

/// What a clip does with the space it does not fill.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum FitMode {
    /// Fill the canvas and crop what does not fit. The default for footage.
    #[default]
    Cover,
    /// Fit inside the canvas and leave bars. Nothing gets cut.
    Contain,
    /// Fill the canvas and change the shape of the picture.
    Stretch,
}

/// Where a clip sits on the canvas, in fractions of the canvas.
///
/// `x` and `y` name the CENTRE of the clip. `0.5, 0.5` is the middle of the
/// canvas in every aspect. The renderer multiplies by the pixel size it was
/// given, so the same numbers place the clip on a 1920x1080 canvas and on a
/// 1080x1920 one.
///
/// `scale` and `rotation_deg` carry no unit that depends on the canvas either,
/// so they stay free. `scale` above 1.0 zooms in, and a document that clamped it
/// could never punch in on a face for the vertical cut.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Transform {
    /// The centre of the clip across the canvas. 0.0 is the left edge.
    x: f32,
    /// The centre of the clip down the canvas. 0.0 is the top edge.
    y: f32,
    /// The size against the canvas fit. 1.0 leaves the fit alone.
    scale: f32,
    /// The turn in degrees, clockwise.
    rotation_deg: f32,
    /// How solid the clip is. 0.0 is invisible, 1.0 is solid.
    opacity: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            scale: 1.0,
            rotation_deg: 0.0,
            opacity: 1.0,
        }
    }
}

impl Transform {
    /// Build a transform. `x`, `y`, and `opacity` clamp into 0.0 to 1.0.
    ///
    /// A position outside the canvas is a clip that nobody can see, and it
    /// reaches the document only through a typing error or a bad import.
    #[must_use]
    pub fn new(x: f32, y: f32, scale: f32, rotation_deg: f32, opacity: f32) -> Self {
        Self {
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
            scale: scale.max(0.0),
            rotation_deg,
            opacity: opacity.clamp(0.0, 1.0),
        }
    }

    /// The centre of the clip across the canvas.
    #[must_use]
    pub const fn x(self) -> f32 {
        self.x
    }

    /// The centre of the clip down the canvas.
    #[must_use]
    pub const fn y(self) -> f32 {
        self.y
    }

    /// The size against the canvas fit.
    #[must_use]
    pub const fn scale(self) -> f32 {
        self.scale
    }

    /// The turn in degrees, clockwise.
    #[must_use]
    pub const fn rotation_deg(self) -> f32 {
        self.rotation_deg
    }

    /// How solid the clip is.
    #[must_use]
    pub const fn opacity(self) -> f32 {
        self.opacity
    }
}

/// What a clip shows.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ClipSource {
    /// A range of a file on disk.
    Media {
        /// The path as the user gave it. It is never resolved here.
        path: PathBuf,
        /// The first tick to read from the source.
        source_in: Ticks,
        /// The tick after the last one to read from the source.
        source_out: Ticks,
    },
    // `TASK-0105` adds `Text` here. The enum exists today so that the command
    // bus adds a variant instead of reshaping every clip.
}

/// One piece of picture or sound on a track.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Clip {
    id: ClipId,
    source: ClipSource,
    /// Where the clip starts on the timeline.
    start: Ticks,
    fit: FitMode,
    transform: Transform,
    /// A framing that only one aspect uses. Absent means "use `transform`".
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    per_aspect: BTreeMap<Aspect, Transform>,
}

impl Clip {
    /// The id of this clip.
    #[must_use]
    pub const fn id(&self) -> ClipId {
        self.id
    }

    /// What the clip shows.
    #[must_use]
    pub const fn source(&self) -> &ClipSource {
        &self.source
    }

    /// The path of the source, when the clip reads a file.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match &self.source {
            ClipSource::Media { path, .. } => Some(path),
        }
    }

    /// Where the clip starts on the timeline.
    #[must_use]
    pub const fn start(&self) -> Ticks {
        self.start
    }

    /// How long the clip runs.
    #[must_use]
    pub fn duration(&self) -> Ticks {
        match self.source {
            ClipSource::Media {
                source_in,
                source_out,
                ..
            } => source_out - source_in,
        }
    }

    /// The tick after the last one this clip covers.
    #[must_use]
    pub fn end(&self) -> Ticks {
        self.start + self.duration()
    }

    /// What the clip does with the space it does not fill.
    #[must_use]
    pub const fn fit(&self) -> FitMode {
        self.fit
    }

    /// The framing that every aspect uses unless it overrides it.
    #[must_use]
    pub const fn transform(&self) -> Transform {
        self.transform
    }

    /// The framing for one aspect.
    ///
    /// 🔑 **This is the fallback that makes two exports one edit.** A clip framed
    /// once works in both cuts. A clip that needs the subject moved for the tall
    /// cut carries an override for `Portrait` alone, and the wide cut never
    /// changes.
    #[must_use]
    pub fn transform_for(&self, aspect: Aspect) -> Transform {
        self.per_aspect
            .get(&aspect)
            .copied()
            .unwrap_or(self.transform)
    }

    /// The aspects that carry an override today.
    pub fn overridden_aspects(&self) -> impl Iterator<Item = Aspect> + '_ {
        self.per_aspect.keys().copied()
    }
}

/// What a track carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TrackKind {
    /// Picture.
    #[default]
    Video,
    /// Sound.
    Audio,
}

/// One lane of the timeline.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Track {
    id: TrackId,
    name: String,
    kind: TrackKind,
    clips: Vec<Clip>,
}

impl Track {
    /// The id of this track.
    #[must_use]
    pub const fn id(&self) -> TrackId {
        self.id
    }

    /// The name the user gave the track.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Picture or sound.
    #[must_use]
    pub const fn kind(&self) -> TrackKind {
        self.kind
    }

    /// Every clip on this track, in the order it was added.
    #[must_use]
    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    /// The tick after the last one this track covers.
    #[must_use]
    pub fn end(&self) -> Ticks {
        self.clips
            .iter()
            .map(Clip::end)
            .max()
            .unwrap_or(Ticks::ZERO)
    }
}

/// The project.
///
/// Read it through these methods. **The only way to change it is the command
/// bus**, which `TASK-0105` adds.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Document {
    /// The frame rate the export runs at. It is not a canvas size.
    timebase: Rational,
    tracks: Vec<Track>,
    next_track: u64,
    next_clip: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self::new(Rational::FPS_30)
    }
}

impl Document {
    /// An empty project at a frame rate.
    #[must_use]
    pub const fn new(timebase: Rational) -> Self {
        Self {
            timebase,
            tracks: Vec::new(),
            next_track: 1,
            next_clip: 1,
        }
    }

    /// The frame rate the export runs at.
    #[must_use]
    pub const fn timebase(&self) -> Rational {
        self.timebase
    }

    /// Every track, top to bottom.
    #[must_use]
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// One track by id.
    #[must_use]
    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    /// One clip by id, with the track that holds it.
    #[must_use]
    pub fn clip(&self, id: ClipId) -> Option<(&Track, &Clip)> {
        self.tracks
            .iter()
            .find_map(|t| t.clips.iter().find(|c| c.id == id).map(|c| (t, c)))
    }

    /// The tick after the last one the project covers.
    #[must_use]
    pub fn duration(&self) -> Ticks {
        self.tracks
            .iter()
            .map(Track::end)
            .max()
            .unwrap_or(Ticks::ZERO)
    }

    /// How many clips the project holds.
    #[must_use]
    pub fn clip_count(&self) -> usize {
        self.tracks.iter().map(|t| t.clips.len()).sum()
    }
}

/// The builders that the command bus uses.
///
/// These are `pub(crate)` on purpose. **A caller outside this crate must go
/// through `Document::apply`**, so that undo, autosave, and the MCP tools all see
/// every change. `TASK-0105` writes that method.
// 📌 REMOVE THIS ATTRIBUTE IN TASK-0105, then rebuild.
// `Document::apply` calls these, so the lint goes quiet on its own. `expect`
// would say so louder, and it cannot be used here: the tests below already call
// some of these methods, so the lint fires in one build target and not in the
// other.
#[allow(dead_code, reason = "TASK-0105 calls these from Document::apply")]
impl Document {
    pub(crate) fn mint_track_id(&mut self) -> TrackId {
        let id = TrackId(self.next_track);
        self.next_track += 1;
        id
    }

    pub(crate) fn mint_clip_id(&mut self) -> ClipId {
        let id = ClipId(self.next_clip);
        self.next_clip += 1;
        id
    }

    pub(crate) fn push_track(&mut self, name: String, kind: TrackKind) -> TrackId {
        let id = self.mint_track_id();
        self.tracks.push(Track {
            id,
            name,
            kind,
            clips: Vec::new(),
        });
        id
    }

    pub(crate) fn track_mut(&mut self, id: TrackId) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    pub(crate) fn clip_mut(&mut self, id: ClipId) -> Option<&mut Clip> {
        self.tracks
            .iter_mut()
            .find_map(|t| t.clips.iter_mut().find(|c| c.id == id))
    }
}

#[allow(dead_code, reason = "TASK-0105 calls these from Document::apply")]
impl Track {
    pub(crate) fn push_clip(&mut self, clip: Clip) {
        self.clips.push(clip);
    }

    pub(crate) fn remove_clip(&mut self, id: ClipId) -> Option<Clip> {
        let at = self.clips.iter().position(|c| c.id == id)?;
        Some(self.clips.remove(at))
    }
}

#[allow(dead_code, reason = "TASK-0105 calls these from Document::apply")]
impl Clip {
    pub(crate) fn new(id: ClipId, source: ClipSource, start: Ticks) -> Self {
        Self {
            id,
            source,
            start,
            fit: FitMode::default(),
            transform: Transform::default(),
            per_aspect: BTreeMap::new(),
        }
    }

    pub(crate) fn set_range(&mut self, source_in: Ticks, source_out: Ticks) {
        match &mut self.source {
            ClipSource::Media {
                source_in: current_in,
                source_out: current_out,
                ..
            } => {
                *current_in = source_in;
                *current_out = source_out;
            }
        }
    }

    pub(crate) fn set_start(&mut self, start: Ticks) {
        self.start = start;
    }

    pub(crate) fn set_transform(&mut self, transform: Transform) {
        self.transform = transform;
    }

    pub(crate) fn set_transform_for(&mut self, aspect: Aspect, transform: Option<Transform>) {
        match transform {
            Some(t) => {
                self.per_aspect.insert(aspect, t);
            }
            None => {
                self.per_aspect.remove(&aspect);
            }
        }
    }

    pub(crate) fn set_fit(&mut self, fit: FitMode) {
        self.fit = fit;
    }

    pub(crate) fn range(&self) -> (Ticks, Ticks) {
        match self.source {
            ClipSource::Media {
                source_in,
                source_out,
                ..
            } => (source_in, source_out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_document_with_one_clip() -> (Document, TrackId, ClipId) {
        let mut doc = Document::new(Rational::FPS_29_97);
        let track = doc.push_track("V1".to_owned(), TrackKind::Video);
        let clip_id = doc.mint_clip_id();
        let clip = Clip::new(
            clip_id,
            ClipSource::Media {
                path: PathBuf::from("footage/take-01.mp4"),
                source_in: Ticks::ZERO,
                source_out: Ticks::from_secs(4),
            },
            Ticks::from_secs(1),
        );
        doc.track_mut(track)
            .expect("the track exists")
            .push_clip(clip);
        (doc, track, clip_id)
    }

    #[test]
    fn a_clip_survives_a_round_trip_through_json() {
        let (doc, _, clip_id) = a_document_with_one_clip();
        let json = serde_json::to_string(&doc).expect("the document must serialize");
        let back: Document = serde_json::from_str(&json).expect("the document must deserialize");

        assert_eq!(back, doc, "the round trip changed the document");
        let (_, clip) = back.clip(clip_id).expect("the clip must survive");
        assert_eq!(clip.path(), Some(Path::new("footage/take-01.mp4")));
        assert_eq!(clip.duration(), Ticks::from_secs(4));
        assert_eq!(clip.start(), Ticks::from_secs(1));
        assert_eq!(clip.end(), Ticks::from_secs(5));
    }

    #[test]
    fn a_clip_with_an_override_survives_a_round_trip() {
        let (mut doc, _, clip_id) = a_document_with_one_clip();
        let punched_in = Transform::new(0.5, 0.35, 1.8, 0.0, 1.0);
        doc.clip_mut(clip_id)
            .expect("the clip exists")
            .set_transform_for(Aspect::Portrait, Some(punched_in));

        let json = serde_json::to_string(&doc).expect("the document must serialize");
        let back: Document = serde_json::from_str(&json).expect("the document must deserialize");
        assert_eq!(back, doc);
        let (_, clip) = back.clip(clip_id).expect("the clip must survive");
        assert_eq!(clip.transform_for(Aspect::Portrait), punched_in);
    }

    /// 🔑 The fallback that makes two exports one edit.
    #[test]
    fn an_absent_override_falls_back_to_the_base_transform() {
        let (mut doc, _, clip_id) = a_document_with_one_clip();
        let base = Transform::new(0.4, 0.6, 1.2, 15.0, 0.8);
        let clip = doc.clip_mut(clip_id).expect("the clip exists");
        clip.set_transform(base);

        // No override: both cuts read the same framing.
        assert_eq!(clip.transform_for(Aspect::Landscape), base);
        assert_eq!(clip.transform_for(Aspect::Portrait), base);
        assert_eq!(clip.overridden_aspects().count(), 0);

        // One override: the other cut does not move.
        let tall = Transform::new(0.5, 0.3, 2.0, 0.0, 1.0);
        clip.set_transform_for(Aspect::Portrait, Some(tall));
        assert_eq!(clip.transform_for(Aspect::Portrait), tall);
        assert_eq!(clip.transform_for(Aspect::Landscape), base);

        // Remove it and the fallback returns.
        clip.set_transform_for(Aspect::Portrait, None);
        assert_eq!(clip.transform_for(Aspect::Portrait), base);
        assert_eq!(clip.overridden_aspects().count(), 0);
    }

    #[test]
    fn a_transform_clamps_the_position_and_the_opacity() {
        let wild = Transform::new(-3.0, 9.0, -1.0, 400.0, 5.0);
        assert_eq!(wild.x(), 0.0);
        assert_eq!(wild.y(), 1.0);
        assert_eq!(wild.opacity(), 1.0);
        assert_eq!(wild.scale(), 0.0);
        // Rotation carries no canvas unit, so it stays as it was given.
        assert_eq!(wild.rotation_deg(), 400.0);
        // Scale above 1.0 is legal: the tall cut often punches in.
        assert_eq!(Transform::new(0.5, 0.5, 2.5, 0.0, 1.0).scale(), 2.5);
    }

    #[test]
    fn an_aspect_reports_its_ratio_and_never_a_size() {
        assert_eq!(Aspect::Landscape.ratio(), Rational::of(16, 9));
        assert_eq!(Aspect::Portrait.ratio(), Rational::of(9, 16));
        assert_eq!(Aspect::ALL.len(), 2);
    }

    #[test]
    fn ids_are_minted_once_and_never_repeat() {
        let mut doc = Document::default();
        let first = doc.mint_clip_id();
        let second = doc.mint_clip_id();
        assert_ne!(first, second);

        let track_a = doc.push_track("V1".to_owned(), TrackKind::Video);
        let track_b = doc.push_track("A1".to_owned(), TrackKind::Audio);
        assert_ne!(track_a, track_b);
        assert_eq!(doc.track(track_b).map(Track::kind), Some(TrackKind::Audio));
    }

    #[test]
    fn the_duration_covers_the_last_clip_of_every_track() {
        let (mut doc, _, _) = a_document_with_one_clip();
        assert_eq!(doc.duration(), Ticks::from_secs(5));

        let audio = doc.push_track("A1".to_owned(), TrackKind::Audio);
        let clip_id = doc.mint_clip_id();
        doc.track_mut(audio)
            .expect("the track exists")
            .push_clip(Clip::new(
                clip_id,
                ClipSource::Media {
                    path: PathBuf::from("footage/voice.wav"),
                    source_in: Ticks::ZERO,
                    source_out: Ticks::from_secs(12),
                },
                Ticks::ZERO,
            ));
        assert_eq!(doc.duration(), Ticks::from_secs(12));
        assert_eq!(doc.clip_count(), 2);
    }

    #[test]
    fn removing_a_clip_returns_it_and_leaves_the_track() {
        let (mut doc, track, clip_id) = a_document_with_one_clip();
        let taken = doc
            .track_mut(track)
            .expect("the track exists")
            .remove_clip(clip_id);
        assert_eq!(taken.map(|c| c.id()), Some(clip_id));
        assert_eq!(doc.clip_count(), 0);
        assert!(doc.clip(clip_id).is_none());
    }
}
