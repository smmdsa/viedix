//! The picture panel.
//!
//! It shows the frame at the playhead, next to a colour bar reference.
//!
//! # The UI thread never decodes
//!
//! **Measured on 2026-08-16: one decode of a 1418x754 frame costs about 105 ms.**
//! A window redraws sixty times a second, which leaves 16 ms a frame. So the
//! decode lives on a worker, and this panel reads whatever is already in memory.
//!
//! When the frame at the playhead is not here yet, **the panel keeps the last
//! good picture on screen**. It never goes black, because a black flash reads as
//! a fault in the file.
//!
//! # Why the bars are there
//!
//! 🔑 **A frame of somebody's footage can look wrong in a way nobody can name.**
//! On a colour bar, a wrong matrix shows as a green that is not the green everyone
//! knows. The bars are the one file on this machine that declares its own colour,
//! so they are the only fixed point to judge the rest against.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui;
use vedit_core::{Clip, Document, Rational, Ticks, TrackKind};
use vedit_media::{
    ColourInterpretation, ColourMatrix, DEFAULT_BYTE_CAP, FrameCache, MediaInfo, RUN_LENGTH,
    decode_frame_as,
};

/// Which clip the playhead sits on, and where inside its source that lands.
///
/// 🔑 **The timeline decides what the preview shows, not the other way round.**
/// A preview bolted to one file looks right until the playhead crosses a cut, and
/// then it quietly shows the wrong footage.
#[must_use]
pub fn clip_under(document: &Document, at: Ticks) -> Option<(&Clip, Ticks)> {
    document
        .tracks()
        .iter()
        .filter(|track| track.kind() == TrackKind::Video)
        .flat_map(|track| track.clips())
        .find(|clip| clip.covers(at))
        // The mapping lives in `core`, next to the command that splits a clip.
        // Two copies of it would disagree on the day one of them changed.
        .and_then(|clip| clip.source_position(at).map(|inside| (clip, inside)))
}

/// The clip the playhead reaches next, and the first tick of its source.
///
/// 🔴 **A cut is where playback stalls, and it stalls for a reason no cache can
/// fix after the fact.** The next clip reads a DIFFERENT file, so its cache is
/// cold and its worker has not started a process. The first frame after the cut
/// costs the full 105 ms unless somebody asked for it early.
///
/// It reads the same video tracks as [`clip_under`], in the same order, so the
/// clip it names is the clip the preview will show.
#[must_use]
pub fn next_clip_after(document: &Document, at: Ticks) -> Option<(&Clip, Ticks)> {
    document
        .tracks()
        .iter()
        .filter(|track| track.kind() == TrackKind::Video)
        .flat_map(|track| track.clips())
        .filter(|clip| clip.start() > at && clip.path().is_some())
        .min_by_key(|clip| clip.start().0)
        .and_then(|clip| {
            clip.source_position(clip.start())
                .map(|inside| (clip, inside))
        })
}

/// One picture on screen, and the caches behind it.
pub struct Preview {
    /// Every source the project uses, by path.
    sources: HashMap<PathBuf, MediaInfo>,
    /// One cache and one worker per source.
    caches: HashMap<PathBuf, FrameCache>,
    /// The source the playhead sits on right now.
    current: Option<PathBuf>,
    /// The texture of the last frame that arrived.
    texture: Option<egui::TextureHandle>,
    /// Which source and frame number the texture holds.
    shown: Option<(PathBuf, i64)>,
    /// The colour bar reference.
    bars_texture: Option<egui::TextureHandle>,
    /// The bars on their way from a thread of their own.
    ///
    /// 🔴 **They used to be decoded right here, on the UI thread.** That is one
    /// ffmpeg process, and the first one on a machine is a cold start: it was the
    /// real stall behind the alarm of 2026-08-16. The module says the UI thread
    /// never decodes, so it must never decode.
    bars_arriving: Option<std::sync::mpsc::Receiver<vedit_media::Frame>>,
    /// A matrix the user forced, to see the difference with their own eyes.
    forced: Option<ColourMatrix>,
    /// How the colour of the picture on screen was read.
    colour: Option<ColourInterpretation>,
    /// The rate every cache decodes to. It turns a run into a stretch of time.
    grid: Rational,
    /// How many frames sat ready ahead of the playhead at the last refresh.
    ///
    /// The status bar shows it. `TASK-0702` is a change nobody can see without
    /// this number, because a cache that works and a cache that is lucky look
    /// the same on screen.
    lead: u32,
}

impl Preview {
    /// Build a panel over every source of the project, and a bar reference.
    ///
    /// 🔑 **`grid` is the rate the scrub steps on**, and every cache decodes to
    /// it. Decision `D2`: the grid comes from the project, never from the file.
    pub fn new(sources: Vec<MediaInfo>, bars: Option<MediaInfo>, grid: Rational) -> Self {
        let mut by_path = HashMap::new();
        let mut caches = HashMap::new();
        for info in sources {
            let colour = vedit_media::interpret_colour(&info);
            caches.insert(
                info.path.clone(),
                FrameCache::new(info.clone(), colour, DEFAULT_BYTE_CAP, grid),
            );
            by_path.insert(info.path.clone(), info);
        }

        let bars_arriving = bars.map(|info| {
            let (sender, receiver) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .name("vedit-colour-bars".to_owned())
                .spawn(move || {
                    let colour = ColourInterpretation {
                        matrix: ColourMatrix::Bt709,
                        range: vedit_media::ColourRange::Limited,
                        declared: true,
                    };
                    if let Ok(frame) = decode_frame_as(&info, Ticks::ZERO, colour) {
                        let _ = sender.send(frame);
                    }
                })
                .ok();
            receiver
        });

        Self {
            sources: by_path,
            caches,
            current: None,
            texture: None,
            shown: None,
            bars_texture: None,
            bars_arriving,
            forced: None,
            colour: None,
            grid,
            lead: 0,
        }
    }

    /// How many frames sat ready ahead of the playhead at the last refresh.
    #[must_use]
    pub const fn lead(&self) -> u32 {
        self.lead
    }

    /// How long that lead lasts at the project rate, in whole milliseconds.
    ///
    /// 🔴 **Milliseconds, not `m:ss`.** A lead of seven frames is 233 ms, and the
    /// clock format the rest of the bar uses printed it as `0:00`. The number
    /// that says whether playback holds must not round to zero.
    #[must_use]
    pub fn lead_ms(&self) -> i64 {
        Ticks::from_frame(i64::from(self.lead), self.grid).0 * 1000 / vedit_core::TICKS_PER_SECOND
    }

    /// The file the picture on screen comes from.
    #[must_use]
    pub fn source(&self) -> Option<&MediaInfo> {
        self.current
            .as_ref()
            .and_then(|path| self.sources.get(path))
    }

    /// How many sources the project reads.
    #[must_use]
    pub fn source_count(&self) -> usize {
        self.sources.len()
    }

    /// Which matrix the user forced, when they forced one.
    pub const fn forced(&self) -> Option<ColourMatrix> {
        self.forced
    }

    /// How the colour of the picture on screen was read.
    pub const fn colour(&self) -> Option<ColourInterpretation> {
        self.colour
    }

    /// Whether a picture is on screen yet.
    pub const fn has_picture(&self) -> bool {
        self.texture.is_some()
    }

    /// The cache of the source on screen, for the panel that reports its size.
    #[must_use]
    pub fn cache(&self) -> Option<&FrameCache> {
        self.current.as_ref().and_then(|path| self.caches.get(path))
    }

    /// What every cache holds together.
    #[must_use]
    pub fn total_bytes(&self) -> usize {
        self.caches.values().map(FrameCache::bytes).sum()
    }

    /// Drop every cache, one at a time, and time each one.
    ///
    /// 🔴 **One cache per source, and each one owns a decode worker.** Dropping
    /// them together gives one number for four sources, and the slow one hides
    /// inside it. `TASK-0703` needs to know WHICH source waits, because the answer
    /// points at a file size, a codec, or a seek.
    ///
    /// The colour bars run on a thread of their own, which nobody joins. It is
    /// listed here so a reader does not go looking for it.
    pub fn close(&mut self) {
        crate::trace::mark("  preview: dropping the caches");
        for (path, cache) in std::mem::take(&mut self.caches) {
            let frames = cache.len();
            let busy = cache.is_busy();
            drop(cache);
            crate::trace::mark(&format!(
                "    cache dropped: {} · {frames} frame(s) · decoding: {busy}",
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
            ));
        }
        self.texture = None;
        self.bars_texture = None;
        crate::trace::mark("  preview: textures released");
    }

    /// Force a matrix, or go back to what the file says.
    ///
    /// Every frame in memory was read the other way, so the cache empties.
    pub fn force(&mut self, matrix: Option<ColourMatrix>) {
        self.forced = matrix;
        for (path, cache) in &mut self.caches {
            if let Some(info) = self.sources.get(path) {
                cache.set_colour(colour_for(info, matrix));
            }
        }
        self.shown = None;
    }

    /// Take whatever a worker finished, and put it on screen.
    ///
    /// 🔴 **Nothing here waits.** It reads a cache, and the cache answers from
    /// memory or answers nothing.
    pub fn refresh(&mut self, ctx: &egui::Context, document: &Document, at: Ticks, playing: bool) {
        if self.bars_texture.is_none() {
            self.load_bars(ctx);
        }
        // Every worker gets its results collected, not only the one on screen.
        for cache in self.caches.values_mut() {
            cache.poll();
        }

        let Some((clip, source_at)) = clip_under(document, at) else {
            // A gap in the timeline. Keep the last picture and say nothing new.
            self.lead = 0;
            return;
        };
        let clip_end = clip.end();
        let Some(path) = clip.path().map(std::path::Path::to_path_buf) else {
            return;
        };
        self.current = Some(path.clone());

        // 🔴 The next clip is warmed BEFORE the current cache is borrowed. It
        // reads a different file, so it is a different cache and a different
        // worker: the two never contend, and the order only exists because
        // `next_clip_to_warm` borrows the document while `caches` is borrowed
        // mutably. The borrow checker is naming a real sequence here.
        if playing
            && let Some((next_path, next_at)) = self.next_clip_to_warm(document, at, clip_end)
            && let Some(next) = self.caches.get_mut(&next_path)
        {
            next.warm(next_at);
        }

        let Some(cache) = self.caches.get_mut(&path) else {
            return;
        };
        // 🔑 Prefetch only while the transport plays. A scrub JUMPS, so the run
        // after the last position is the one least likely to be wanted next, and
        // fetching it would spend the byte cap on a guess.
        if playing {
            cache.play_from(source_at);
        }
        self.lead = cache.ready_ahead(source_at);
        let wanted = cache.index_of(source_at);
        let past_the_end = cache.past_the_end(source_at);

        // 🔴 **Take the best picture available, not only the exact one.** A source
        // that decodes slower than it plays used to freeze the window for good:
        // the playhead ran away, the exact number was never in memory again, and
        // nothing ever replaced the last texture. `sprints/sprints.md` says the
        // preview drops frames and stays usable, and it did not. `TASK-0706`.
        let Some((shown_index, frame)) = cache.frame_near(source_at) else {
            if !past_the_end {
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            }
            return;
        };

        // 🔑 Upload only when the picture actually changed. One phone frame is
        // 8,3 MB, and re-uploading it on every redraw would spend more on the bus
        // than the decode spends on the file.
        if self.shown.as_ref() != Some(&(path.clone(), shown_index)) {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [frame.width as usize, frame.height as usize],
                &frame.rgba,
            );
            self.colour = Some(frame.colour);
            self.texture = Some(ctx.load_texture("preview", image, egui::TextureOptions::LINEAR));
            self.shown = Some((path, shown_index));
        }

        // The picture on screen is a stand-in, so come back for the real one.
        //
        // 🔴 **Only while it can still arrive.** Past the last picture of the file
        // the answer never comes, and a window that asks to be woken for it never
        // goes idle: 16 ms later it misses again and drags at 60 wake-ups a
        // second. The playhead lands there at the end of every play. `TASK-0705`.
        if shown_index != wanted && !past_the_end {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    /// The next clip to warm, when the playhead is close enough to its cut.
    ///
    /// 🔑 **Close enough is measured in DECODE time, not in taste.** One run is
    /// [`RUN_LENGTH`] frames and it costs about 105 ms. The warm-up starts one
    /// run of playing time before the cut, so the process has started and the
    /// first frames have arrived by the time the playhead gets there.
    ///
    /// Returns `None` when the cut is still far, when nothing follows, or when
    /// the next clip reads the same file as this one. The same file means the
    /// same cache and the same worker, and warming it would cancel the run the
    /// playhead is living on.
    fn next_clip_to_warm(
        &self,
        document: &Document,
        at: Ticks,
        clip_end: Ticks,
    ) -> Option<(PathBuf, Ticks)> {
        let lead = Ticks::from_frame(i64::from(RUN_LENGTH), self.grid);
        if (clip_end - at).0 > lead.0 {
            return None;
        }
        let (next, next_at) = next_clip_after(document, at)?;
        let next_path = next.path()?.to_path_buf();
        if self.current.as_ref() == Some(&next_path) {
            return None;
        }
        Some((next_path, next_at))
    }

    /// Take the bars if their thread finished. This never waits.
    fn load_bars(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.bars_arriving.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok(frame) => {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width as usize, frame.height as usize],
                    &frame.rgba,
                );
                self.bars_texture =
                    Some(ctx.load_texture("colour-bars", image, egui::TextureOptions::LINEAR));
                self.bars_arriving = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            // The thread gave up. Stop asking; the panel works without bars.
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.bars_arriving = None,
        }
    }

    /// Draw the picture, the bars, and what was assumed about the colour.
    pub fn draw(&self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(area, 4, egui::Color32::from_gray(16));

        if let Some(message) = self.cache().and_then(FrameCache::error) {
            ui.painter().text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                message,
                egui::FontId::proportional(13.0),
                egui::Color32::from_rgb(230, 120, 110),
            );
            return;
        }
        let Some(texture) = &self.texture else {
            ui.painter().text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                if self.sources.is_empty() {
                    "no source. Put a video in media/ and start again"
                } else {
                    "decoding the first frame…"
                },
                egui::FontId::proportional(15.0),
                egui::Color32::from_gray(80),
            );
            return;
        };

        // The bars take a strip on the right, and the picture takes the rest.
        let strip = (area.width() * 0.28).min(360.0);
        let picture_area = egui::Rect::from_min_max(
            area.min + egui::vec2(8.0, 8.0),
            egui::pos2(area.right() - strip - 12.0, area.bottom() - 34.0),
        );
        draw_fitted(ui, texture, picture_area);

        if let Some(bars) = &self.bars_texture {
            let bars_area = egui::Rect::from_min_max(
                egui::pos2(area.right() - strip - 4.0, area.top() + 8.0),
                egui::pos2(area.right() - 8.0, area.bottom() - 34.0),
            );
            draw_fitted(ui, bars, bars_area);
            ui.painter().text(
                egui::pos2(bars_area.center().x, bars_area.top() - 2.0),
                egui::Align2::CENTER_BOTTOM,
                "reference · BT.709 declared",
                egui::FontId::monospace(10.0),
                egui::Color32::from_gray(120),
            );
        }

        self.draw_colour_note(ui, area);
    }

    /// Say what was assumed, and say loudly when it was a guess.
    fn draw_colour_note(&self, ui: &egui::Ui, area: egui::Rect) {
        let Some(colour) = self.colour else {
            return;
        };
        let (text, tint) = if self.forced.is_some() {
            (
                format!(
                    "FORCED {:?} · {:?} — you are overriding the file, press 7 / 6 / 0",
                    colour.matrix, colour.range
                ),
                egui::Color32::from_rgb(240, 190, 90),
            )
        } else if colour.declared {
            (
                format!(
                    "{:?} · {:?} — the file declares this",
                    colour.matrix, colour.range
                ),
                egui::Color32::from_gray(150),
            )
        } else {
            (
                format!(
                    "{:?} · {:?} — GUESSED. The file declares no colour at all. \
                     Press 6 to see BT.601, 7 for BT.709, 0 to go back",
                    colour.matrix, colour.range
                ),
                egui::Color32::from_rgb(240, 160, 90),
            )
        };
        ui.painter().text(
            egui::pos2(area.left() + 10.0, area.bottom() - 22.0),
            egui::Align2::LEFT_TOP,
            text,
            egui::FontId::monospace(11.0),
            tint,
        );
    }
}

/// How to read the colour of a file, with a forced matrix taken into account.
#[must_use]
pub fn colour_for(info: &MediaInfo, forced: Option<ColourMatrix>) -> ColourInterpretation {
    let base = vedit_media::interpret_colour(info);
    match forced {
        Some(matrix) => ColourInterpretation { matrix, ..base },
        None => base,
    }
}

/// Draw a texture inside a box, keeping its shape.
fn draw_fitted(ui: &egui::Ui, texture: &egui::TextureHandle, box_area: egui::Rect) {
    let size = texture.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 || box_area.width() <= 0.0 || box_area.height() <= 0.0 {
        return;
    }
    let scale = (box_area.width() / size.x).min(box_area.height() / size.y);
    let drawn = size * scale;
    let rect = egui::Rect::from_center_size(box_area.center(), drawn);
    egui::Image::new(texture)
        .tint(egui::Color32::WHITE)
        .paint_at(ui, rect);
    ui.painter().rect_stroke(
        rect,
        0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(60)),
        egui::StrokeKind::Outside,
    );
}
