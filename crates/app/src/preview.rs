//! The picture panel.
//!
//! It decodes one frame at the playhead and draws it, next to a colour bar
//! reference.
//!
//! # Why the bars are there
//!
//! 🔑 **A frame of somebody's footage can look wrong in a way nobody can name.**
//! On a colour bar, a wrong matrix shows as a green that is not the green everyone
//! knows. The bars are the one file on this machine that declares its own colour,
//! so they are the only fixed point to judge the rest against.
//!
//! # What this panel does NOT do yet
//!
//! It decodes on the UI thread, and only when the pointer is not dragging. A
//! decode takes tens of milliseconds, so a decode per dragged pixel would stall
//! the window. **`TASK-0204` owns the worker thread and the cache.** Until then
//! the picture catches up when you let go.

use eframe::egui;
use vedit_core::Ticks;
use vedit_media::{ColourInterpretation, ColourMatrix, MediaInfo, decode_frame_as};

/// One picture on screen, and what it took to get there.
pub struct Preview {
    /// The file the picture comes from.
    source: Option<MediaInfo>,
    /// The colour bar reference.
    bars: Option<MediaInfo>,
    /// The texture of the last frame that came back.
    texture: Option<egui::TextureHandle>,
    /// The texture of the bars.
    bars_texture: Option<egui::TextureHandle>,
    /// Where the picture on screen was taken from.
    shown_at: Option<Ticks>,
    /// A matrix the user forced, to see the difference with their own eyes.
    forced: Option<ColourMatrix>,
    /// What the last decode reported, when it failed.
    error: Option<String>,
    /// How the colour of the last frame was read.
    colour: Option<ColourInterpretation>,
}

impl Preview {
    /// Build a panel over a source, and over a bar reference.
    pub fn new(source: Option<MediaInfo>, bars: Option<MediaInfo>) -> Self {
        Self {
            source,
            bars,
            texture: None,
            bars_texture: None,
            shown_at: None,
            forced: None,
            error: None,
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

    /// Force a matrix, or go back to what the file says.
    pub const fn force(&mut self, matrix: Option<ColourMatrix>) {
        self.forced = matrix;
        // The picture on screen was read the other way. Ask for it again.
        self.shown_at = None;
    }

    /// How the colour of the picture on screen was read.
    pub const fn colour(&self) -> Option<ColourInterpretation> {
        self.colour
    }

    /// Decode the frame at the playhead, when the picture is out of date.
    ///
    /// `busy` says the user is dragging. A decode per dragged pixel would stall
    /// the window, so the picture waits until the hand stops.
    pub fn refresh(&mut self, ctx: &egui::Context, at: Ticks, busy: bool) {
        if self.bars_texture.is_none() {
            self.load_bars(ctx);
        }
        let Some(info) = self.source.clone() else {
            return;
        };
        if busy || self.shown_at == Some(at) {
            return;
        }
        let colour = colour_for(&info, self.forced);
        match decode_frame_as(&info, at.min(info.video_duration), colour) {
            Ok(frame) => {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width as usize, frame.height as usize],
                    &frame.rgba,
                );
                self.texture =
                    Some(ctx.load_texture("preview", image, egui::TextureOptions::LINEAR));
                self.colour = Some(frame.colour);
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        self.shown_at = Some(at);
    }

    fn load_bars(&mut self, ctx: &egui::Context) {
        let Some(bars) = self.bars.clone() else {
            return;
        };
        let colour = ColourInterpretation {
            matrix: ColourMatrix::Bt709,
            range: vedit_media::ColourRange::Limited,
            declared: true,
        };
        if let Ok(frame) = decode_frame_as(&bars, Ticks::ZERO, colour) {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [frame.width as usize, frame.height as usize],
                &frame.rgba,
            );
            self.bars_texture =
                Some(ctx.load_texture("colour-bars", image, egui::TextureOptions::LINEAR));
        }
    }

    /// Draw the picture, the bars, and what was assumed about the colour.
    pub fn draw(&self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(area, 4, egui::Color32::from_gray(16));

        if let Some(message) = &self.error {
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
                "no source. Put a video in media/ and start again",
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
