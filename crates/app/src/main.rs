//! The editor shell.
//!
//! The UI reads the document and sends commands. **It never writes a field of
//! the document.** `vedit-core` has one public mutator and a test that keeps it
//! that way.
//!
//! Today the window draws the timeline, the ruler, and the playhead. There is no
//! picture yet: `TASK-0202` decodes the first frame, and `TASK-0204` connects the
//! playhead to it.

mod timeline;

use eframe::egui;
use timeline::{TimelineView, label_of};
use vedit_core::{Clip, Cmd, Document, Rational, Ticks, TrackKind, UndoStack};

/// The width kept on the left for track names.
const LANE_LABEL_WIDTH: f32 = 96.0;
/// The height of the ruler.
const RULER_HEIGHT: f32 = 26.0;
/// The height of one track lane.
const LANE_HEIGHT: f32 = 58.0;
/// The gap between two lanes.
const LANE_GAP: f32 = 6.0;

fn main() -> eframe::Result<()> {
    // `--screenshot <path>` renders the real window, writes one PNG, and quits.
    //
    // 🔑 **This exists to protect the user's eye, which is the measured
    // bottleneck of this project.** The agent looks at the PNG first and fixes
    // what is obviously wrong, so the user only spends a glance on work that is
    // worth glancing at. It is a real render of the real UI, not a drawing of
    // one. `preview.frame_at` over MCP uses the same idea in sprint 002.
    let mut shot = None;
    let mut playhead = Ticks::ZERO;
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--screenshot" => match args.next() {
                Some(path) => shot = Some(std::path::PathBuf::from(path)),
                None => {
                    eprintln!("--screenshot needs a path. Try: --screenshot shot.png");
                    std::process::exit(2);
                }
            },
            "--playhead" => match args.next().and_then(|s| s.parse::<i64>().ok()) {
                Some(seconds) => playhead = Ticks::from_secs(seconds),
                None => {
                    eprintln!("--playhead needs whole seconds. Try: --playhead 47");
                    std::process::exit(2);
                }
            },
            other => {
                eprintln!("unknown argument {other}. Use --screenshot <path> or --playhead <s>");
                std::process::exit(2);
            }
        }
    }

    // 🔴 Pick the backends by hand, and leave OpenGL out.
    //
    // Measured on 2026-08-16 under WSL2 and WSLg: the automatic choice and an
    // explicit `gl` both fail with `Device(Lost)`. Vulkan works. Keeping DX12 in
    // the list means the Windows native build still picks the right one there.
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends =
            wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([720.0, 420.0])
            .with_title("vedit — timeline"),
        wgpu_options,
        ..Default::default()
    };
    eframe::run_native(
        "vedit",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(Editor::new(shot, playhead)))
        }),
    )
}

/// Write a captured frame to a PNG.
fn write_png(path: &std::path::Path, image: &egui::ColorImage) -> std::io::Result<()> {
    let mut bytes = Vec::with_capacity(image.pixels.len() * 4);
    for pixel in &image.pixels {
        bytes.extend_from_slice(&pixel.to_array());
    }
    let width = u32::try_from(image.size[0]).unwrap_or(0);
    let height = u32::try_from(image.size[1]).unwrap_or(0);
    image::save_buffer(path, &bytes, width, height, image::ExtendedColorType::Rgba8)
        .map_err(std::io::Error::other)
}

/// The whole application.
struct Editor {
    document: Document,
    history: UndoStack,
    view: TimelineView,
    status: String,
    /// Where to write a screenshot, when the run is a screenshot run.
    shot: Option<std::path::PathBuf>,
    /// Frames drawn so far. The capture waits for the layout to settle.
    frames: u32,
    /// The zoom fits the project once, on the first frame that knows the width.
    fitted: bool,
}

impl Editor {
    fn new(shot: Option<std::path::PathBuf>, playhead: Ticks) -> Self {
        let (document, status) = demo_project();
        let mut view = TimelineView::default();
        view.set_playhead(playhead);
        Self {
            document,
            history: UndoStack::new(),
            view,
            status,
            shot,
            frames: 0,
            fitted: false,
        }
    }

    /// Ask for a frame, save it, and close.
    fn run_the_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.shot.clone() else {
            return;
        };
        self.frames += 1;
        // The first frames lay out fonts and panels. Capture after that.
        if self.frames == 3 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let captured = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(std::sync::Arc::clone(image)),
                _ => None,
            })
        });
        if let Some(image) = captured {
            match write_png(&path, &image) {
                Ok(()) => println!(
                    "wrote {} ({}x{})",
                    path.display(),
                    image.size[0],
                    image.size[1]
                ),
                Err(error) => eprintln!("cannot write {}: {error}", path.display()),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

/// A project to look at, built through the command bus like everything else.
///
/// It runs a little past two minutes, because the `Done when` of `TASK-0203`
/// asks the user to drag the playhead across a two minute project.
fn demo_project() -> (Document, String) {
    let mut doc = Document::new(Rational::FPS_29_97);
    let report = |result: Result<_, vedit_core::EditError>| {
        if let Err(error) = result {
            eprintln!("the demo project failed to build: {error}");
        }
    };

    report(doc.apply(Cmd::AddTrack {
        name: "V1".to_owned(),
        kind: TrackKind::Video,
    }));
    report(doc.apply(Cmd::AddTrack {
        name: "TEXT".to_owned(),
        kind: TrackKind::Video,
    }));
    report(doc.apply(Cmd::AddTrack {
        name: "A1".to_owned(),
        kind: TrackKind::Audio,
    }));

    let video = doc.tracks()[0].id();
    let text = doc.tracks()[1].id();
    let audio = doc.tracks()[2].id();

    let takes = [
        ("footage/opening-wide.mp4", 0_i64, 22_i64),
        ("footage/interview-a.mp4", 22, 41),
        ("footage/b-roll-street.mp4", 63, 18),
        ("footage/interview-b.mp4", 81, 27),
        ("footage/closing-logo.mp4", 108, 14),
    ];
    for (path, start, length) in takes {
        report(doc.apply(Cmd::AddClip {
            track: video,
            source: path.into(),
            at: Ticks::from_secs(start),
            source_in: Ticks::ZERO,
            source_out: Ticks::from_secs(length),
        }));
    }

    for (words, start, length) in [("TITLE CARD", 1_i64, 5_i64), ("SUBSCRIBE", 104, 12)] {
        report(doc.apply(Cmd::AddText {
            track: text,
            text: words.to_owned(),
            at: Ticks::from_secs(start),
            duration: Ticks::from_secs(length),
            style: vedit_core::TextStyle::default(),
        }));
    }

    report(doc.apply(Cmd::AddClip {
        track: audio,
        source: "footage/music-bed.wav".into(),
        at: Ticks::ZERO,
        source_in: Ticks::ZERO,
        source_out: Ticks::from_secs(122),
    }));

    let status = format!(
        "demo project · {} clips · {}",
        doc.clip_count(),
        label_of(doc.duration())
    );
    (doc, status)
}

impl eframe::App for Editor {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong(format!("playhead {}", label_of(self.view.playhead())));
                ui.separator();
                ui.label(format!("duration {}", label_of(self.document.duration())));
                ui.separator();
                ui.label(format!("left edge {}", label_of(self.view.scroll())));
                ui.separator();
                ui.label(format!("{} ticks per pixel", self.view.ticks_per_pixel()));
                ui.separator();
                ui.label(format!("undo depth {}", self.history.depth()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("wheel zooms · shift and wheel pans · drag the playhead");
                });
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("TASK-0203 · no picture yet");
                });
            });
        });

        let lanes = self.document.tracks().len() as f32;
        let timeline_height = RULER_HEIGHT + lanes * (LANE_HEIGHT + LANE_GAP) + LANE_GAP * 2.0;
        egui::TopBottomPanel::bottom("timeline")
            .exact_height(timeline_height)
            .show(ctx, |ui| self.draw_timeline(ui));

        // The preview lands here in TASK-0204. An empty black rectangle reads as
        // a broken window, so the panel says what it is waiting for.
        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = ui.available_rect_before_wrap();
            ui.painter()
                .rect_filled(rect, 4, egui::Color32::from_gray(16));
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "preview",
                egui::FontId::proportional(20.0),
                egui::Color32::from_gray(70),
            );
            ui.painter().text(
                rect.center() + egui::vec2(0.0, 26.0),
                egui::Align2::CENTER_CENTER,
                "TASK-0202 decodes the first frame · TASK-0204 connects it to the playhead",
                egui::FontId::proportional(12.0),
                egui::Color32::from_gray(55),
            );
        });

        self.run_the_screenshot(ctx);
    }
}

impl Editor {
    fn draw_timeline(&mut self, ui: &mut egui::Ui) {
        let lanes = self.document.tracks().len() as f32;
        let height = RULER_HEIGHT + lanes * (LANE_HEIGHT + LANE_GAP) + LANE_GAP;
        let width = ui.available_width().max(LANE_LABEL_WIDTH + 120.0);
        let (response, painter) =
            ui.allocate_painter(egui::vec2(width, height), egui::Sense::click_and_drag());
        let origin = response.rect.min;
        let lane_left = origin.x + LANE_LABEL_WIDTH;
        let lane_width = response.rect.width() - LANE_LABEL_WIDTH;

        // The first frame that knows the lane width sets the zoom to the project.
        if !self.fitted && lane_width > 1.0 {
            self.view.fit(self.document.duration(), lane_width as i64);
            self.fitted = true;
        }

        self.handle_input(ui, &response, lane_left);

        let visuals = ui.visuals().clone();
        painter.rect_filled(response.rect, 4, visuals.extreme_bg_color);

        self.draw_ruler(&painter, origin, lane_left, lane_width);
        self.draw_lanes(&painter, origin, lane_left, lane_width);
        self.draw_playhead(&painter, origin, lane_left, lane_width, height);
    }

    /// The wheel zooms, shift and the wheel pan, and a drag moves the playhead.
    ///
    /// 🔑 **None of this sends a command.** The playhead is not part of the
    /// project, so an undo must never move it.
    fn handle_input(&mut self, ui: &egui::Ui, response: &egui::Response, lane_left: f32) {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        let shift = ui.input(|i| i.modifiers.shift);
        if scroll != 0.0 && response.hovered() {
            let anchor = response
                .hover_pos()
                .map_or(0, |p| (p.x - lane_left).max(0.0) as i64);
            if shift {
                self.view.pan(-(scroll as i64));
            } else {
                self.view.zoom(if scroll > 0.0 { 1 } else { -1 }, anchor);
            }
        }

        if let Some(pos) = response.interact_pointer_pos() {
            let x = (pos.x - lane_left).max(0.0) as i64;
            self.view.set_playhead(self.view.tick_at(x));
        }
    }

    fn draw_ruler(&self, painter: &egui::Painter, origin: egui::Pos2, left: f32, width: f32) {
        let base = origin.y + RULER_HEIGHT;
        painter.line_segment(
            [egui::pos2(left, base), egui::pos2(left + width, base)],
            egui::Stroke::new(1.0, egui::Color32::from_gray(90)),
        );

        let step = self.view.ruler_step();
        let mut at = self.view.first_mark();
        while self.view.x_of(at) < width as i64 {
            let x = left + self.view.x_of(at) as f32;
            painter.line_segment(
                [egui::pos2(x, base - 7.0), egui::pos2(x, base)],
                egui::Stroke::new(1.0, egui::Color32::from_gray(120)),
            );
            painter.text(
                egui::pos2(x + 4.0, origin.y + 4.0),
                egui::Align2::LEFT_TOP,
                label_of(at),
                egui::FontId::monospace(11.0),
                egui::Color32::from_gray(170),
            );
            at = Ticks(at.0 + step);
        }
    }

    fn draw_lanes(&self, painter: &egui::Painter, origin: egui::Pos2, left: f32, width: f32) {
        for (index, track) in self.document.tracks().iter().enumerate() {
            let top = origin.y + RULER_HEIGHT + LANE_GAP + index as f32 * (LANE_HEIGHT + LANE_GAP);
            let lane =
                egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(width, LANE_HEIGHT));
            painter.rect_filled(lane, 3, egui::Color32::from_gray(28));

            painter.text(
                egui::pos2(origin.x + 8.0, top + 6.0),
                egui::Align2::LEFT_TOP,
                track.name(),
                egui::FontId::proportional(13.0),
                egui::Color32::from_gray(190),
            );
            painter.text(
                egui::pos2(origin.x + 8.0, top + 24.0),
                egui::Align2::LEFT_TOP,
                match track.kind() {
                    TrackKind::Video => "video",
                    TrackKind::Audio => "audio",
                },
                egui::FontId::monospace(10.0),
                egui::Color32::from_gray(110),
            );

            for clip in track.clips() {
                self.draw_clip(painter, clip, track.kind(), lane);
            }
        }
    }

    fn draw_clip(&self, painter: &egui::Painter, clip: &Clip, kind: TrackKind, lane: egui::Rect) {
        let x0 = self.view.x_of(clip.start());
        let x1 = self.view.x_of(clip.end());
        if x1 < 0 || x0 > lane.width() as i64 {
            return;
        }
        let left = lane.left() + x0.max(0) as f32;
        let right = lane.left() + x1.min(lane.width() as i64) as f32;
        if right - left < 1.0 {
            return;
        }

        let body = egui::Rect::from_min_max(
            egui::pos2(left, lane.top() + 4.0),
            egui::pos2(right, lane.bottom() - 4.0),
        );
        let (fill, edge) = match (kind, clip.text().is_some()) {
            (_, true) => (
                egui::Color32::from_rgb(96, 72, 132),
                egui::Color32::from_rgb(160, 130, 210),
            ),
            (TrackKind::Video, false) => (
                egui::Color32::from_rgb(38, 84, 110),
                egui::Color32::from_rgb(88, 160, 200),
            ),
            (TrackKind::Audio, false) => (
                egui::Color32::from_rgb(46, 96, 62),
                egui::Color32::from_rgb(96, 176, 120),
            ),
        };
        painter.rect_filled(body, 3, fill);
        painter.rect_stroke(
            body,
            3,
            egui::Stroke::new(1.0, edge),
            egui::StrokeKind::Inside,
        );
        // A name that runs past its own clip reads as the wrong clip.
        let painter = painter.with_clip_rect(body.intersect(lane));

        let name = clip.text().map_or_else(
            || {
                clip.path()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "clip".to_owned())
            },
            str::to_owned,
        );
        if body.width() > 44.0 {
            painter.text(
                egui::pos2(body.left() + 5.0, body.top() + 4.0),
                egui::Align2::LEFT_TOP,
                name,
                egui::FontId::proportional(11.0),
                egui::Color32::from_gray(225),
            );
            painter.text(
                egui::pos2(body.left() + 5.0, body.bottom() - 16.0),
                egui::Align2::LEFT_TOP,
                label_of(clip.duration()),
                egui::FontId::monospace(10.0),
                egui::Color32::from_gray(170),
            );
        }
    }

    fn draw_playhead(
        &self,
        painter: &egui::Painter,
        origin: egui::Pos2,
        left: f32,
        width: f32,
        height: f32,
    ) {
        let x = self.view.x_of(self.view.playhead());
        if x < 0 || x > width as i64 {
            return;
        }
        let x = left + x as f32;
        painter.line_segment(
            [
                egui::pos2(x, origin.y + 2.0),
                egui::pos2(x, origin.y + height - 2.0),
            ],
            egui::Stroke::new(1.5, egui::Color32::from_rgb(235, 90, 80)),
        );
        painter.circle_filled(
            egui::pos2(x, origin.y + 6.0),
            4.0,
            egui::Color32::from_rgb(235, 90, 80),
        );
    }
}
