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

use eframe::egui;
use vedit_core::Ticks;
use vedit_media::{
    ColourInterpretation, ColourMatrix, DEFAULT_BYTE_CAP, FrameCache, MediaInfo, decode_frame_as,
};

/// One picture on screen, and the cache behind it.
pub struct Preview {
    /// The file the picture comes from.
    source: Option<MediaInfo>,
    /// Frames in memory, and the worker that fills them.
    cache: Option<FrameCache>,
    /// The texture of the last frame that arrived.
    texture: Option<egui::TextureHandle>,
    /// Which frame number the texture holds.
    shown_index: Option<i64>,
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
}

impl Preview {
    /// Build a panel over a source, and over a bar reference.
    pub fn new(source: Option<MediaInfo>, bars: Option<MediaInfo>) -> Self {
        let cache = source.clone().map(|info| {
            let colour = vedit_media::interpret_colour(&info);
            FrameCache::new(info, colour, DEFAULT_BYTE_CAP)
        });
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
            source,
            cache,
            texture: None,
            shown_index: None,
            bars_texture: None,
            bars_arriving,
            forced: None,
            colour: None,
        }
    }

    /// The file the picture comes from.
    pub const fn source(&self) -> Option<&MediaInfo> {
        self.source.as_ref()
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

    /// The cache, for the panel that reports its size.
    pub const fn cache(&self) -> Option<&FrameCache> {
        self.cache.as_ref()
    }

    /// Force a matrix, or go back to what the file says.
    ///
    /// Every frame in memory was read the other way, so the cache empties.
    pub fn force(&mut self, matrix: Option<ColourMatrix>) {
        self.forced = matrix;
        let (Some(info), Some(cache)) = (self.source.as_ref(), self.cache.as_mut()) else {
            return;
        };
        cache.set_colour(colour_for(info, matrix));
        self.shown_index = None;
    }

    /// Take whatever the worker finished, and put it on screen.
    ///
    /// 🔴 **Nothing here waits.** It reads the cache, and the cache answers from
    /// memory or answers nothing.
    pub fn refresh(&mut self, ctx: &egui::Context, at: Ticks) {
        if self.bars_texture.is_none() {
            self.load_bars(ctx);
        }
        let Some(cache) = self.cache.as_mut() else {
            return;
        };
        cache.poll();

        let index = cache.index_of(at);
        if self.shown_index == Some(index) {
            return;
        }
        if let Some(frame) = cache.frame_at(at) {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [frame.width as usize, frame.height as usize],
                &frame.rgba,
            );
            self.colour = Some(frame.colour);
            self.texture = Some(ctx.load_texture("preview", image, egui::TextureOptions::LINEAR));
            self.shown_index = Some(index);
        } else {
            // The frame is on its way. Keep the last good picture, and come back.
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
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

        if let Some(message) = self.cache.as_ref().and_then(FrameCache::error) {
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
                match self.source {
                    Some(_) => "decoding the first frame…",
                    None => "no source. Put a video in media/ and start again",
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
