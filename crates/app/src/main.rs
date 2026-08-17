//! The editor shell.
//!
//! The UI reads the document and sends commands. **It never writes a field of
//! the document.** `vedit-core` has one public mutator and a test that keeps it
//! that way.
//!
//! The window draws the timeline, the ruler, the playhead, and the frame under
//! the playhead. `S` cuts the clip there, and `ctrl+Z` puts it back.
//!
//! Three keys exist for one question that no test can answer: `6` and `7` force
//! a colour matrix and `0` returns to what the file declares. Most real files
//! declare nothing, so somebody has to look.

mod preview;
mod timeline;

use eframe::egui;
use preview::Preview;
use timeline::{TimelineView, label_of};
use vedit_core::{Clip, Cmd, Document, Rational, Ticks, TrackKind, UndoStack};
use vedit_media::ColourMatrix;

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
    let mut matrix = None;
    let mut cut_on_start = false;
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
            // Cut once at the playhead before the shutter, so a capture can show
            // the timeline on each side of a cut.
            "--cut" => cut_on_start = true,
            "--matrix" => match args.next().as_deref() {
                Some("601") => matrix = Some(ColourMatrix::Bt601),
                Some("709") => matrix = Some(ColourMatrix::Bt709),
                _ => {
                    eprintln!("--matrix takes 601 or 709");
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
                eprintln!(
                    "unknown argument {other}. Use --screenshot <path>, --playhead <s>, --matrix <601|709> or --cut"
                );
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
            Ok(Box::new(Editor::new(shot, playhead, matrix, cut_on_start)))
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

/// What the timeline needs to know about the mouse and the keys this redraw.
struct InputForTheTimeline {
    wheel_x: f32,
    wheel_y: f32,
    shift: bool,
    middle_down: bool,
    primary_down: bool,
    pointer_moved_by: egui::Vec2,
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
    /// The picture panel.
    preview: Preview,
    /// The longest piece of WORK this window did in one redraw.
    ///
    /// 🔴 **It measures the time inside `update`, and nothing else.**
    ///
    /// The first version of this measured `unstable_dt`, the gap between two
    /// redraws. That number reported over 2000 ms on 2026-08-16 and the window
    /// was not stalling at all: `eframe` runs reactively, so it SLEEPS between
    /// events, and the sleep sits inside the gap. The egui source says so where
    /// `unstable_dt` is declared. **A metric that counts rest as work makes a
    /// healthy window look broken, and it cost the user a false alarm.**
    worst_frame_ms: f32,
    /// Redraws seen. The first few are startup and do not count.
    redraws: u32,
    /// Whether the shutter has been pressed already.
    asked_for_the_shot: bool,
}

impl Editor {
    fn new(
        shot: Option<std::path::PathBuf>,
        playhead: Ticks,
        matrix: Option<ColourMatrix>,
        cut_on_start: bool,
    ) -> Self {
        // Probe once, here. Every later reader takes the answer from this list,
        // so no probe ever runs on the UI thread.
        let probed: Vec<vedit_media::MediaInfo> = media_sources()
            .iter()
            .filter_map(|path| match vedit_media::probe(path) {
                Ok(info) => Some(info),
                Err(error) => {
                    eprintln!("cannot read {}: {error}", path.display());
                    None
                }
            })
            .collect();
        let (document, status) = demo_project(&probed);
        let mut view = TimelineView::default();
        view.set_playhead(playhead);
        let mut editor = Self {
            document,
            history: UndoStack::new(),
            view,
            status,
            shot,
            frames: 0,
            fitted: false,
            worst_frame_ms: 0.0,
            redraws: 0,
            asked_for_the_shot: false,
            preview: {
                let mut preview = Preview::new(probed, colour_bars());
                preview.force(matrix);
                preview
            },
        };
        if cut_on_start {
            editor.cut_at_the_playhead();
        }
        editor
    }

    /// Cut the clip under the playhead in two.
    ///
    /// 🔴 **The UI adds no logic here.** It finds the clip, sends one command,
    /// and keeps the answer for undo. Where the cut lands and what the two halves
    /// read is decided in `vedit-core`, by the one method that may change a
    /// document.
    ///
    /// The playhead does not move. It is view state, and a cut is not a reason to
    /// lose your place.
    fn cut_at_the_playhead(&mut self) {
        let at = self.view.playhead();
        let Some((clip, _)) = preview::clip_under(&self.document, at) else {
            self.status = format!("nothing to cut at {}", label_of(at));
            return;
        };
        let id = clip.id();
        match self.document.apply(Cmd::SplitClip { clip: id, at }) {
            Ok(undo) => {
                self.history.push(undo);
                self.status = format!(
                    "cut at {} · {} clips",
                    label_of(at),
                    self.document.clip_count()
                );
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    /// Undo one step, through the same `apply` as everything else.
    fn step_back(&mut self) {
        match self.history.undo(&mut self.document) {
            Ok(true) => {
                self.status = format!("undo · {} clips", self.document.clip_count());
            }
            Ok(false) => self.status = "nothing to undo".to_owned(),
            Err(error) => self.status = error.to_string(),
        }
    }

    /// Redo one step.
    fn step_forward(&mut self) {
        match self.history.redo(&mut self.document) {
            Ok(true) => {
                self.status = format!("redo · {} clips", self.document.clip_count());
            }
            Ok(false) => self.status = "nothing to redo".to_owned(),
            Err(error) => self.status = error.to_string(),
        }
    }

    /// Keep the longest piece of work, so the scrub can be judged by a number.
    ///
    /// `started` is taken at the top of `update`, so this covers exactly what
    /// this window did and none of the time it spent waiting.
    fn watch_the_frame_time(&mut self, started: std::time::Instant) {
        self.redraws += 1;
        // The first redraws build fonts, textures and the window itself.
        if self.redraws < 5 {
            return;
        }
        let worked = started.elapsed().as_secs_f32() * 1000.0;
        self.worst_frame_ms = self.worst_frame_ms.max(worked);
    }

    /// Ask for a frame, save it, and close.
    fn run_the_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.shot.clone() else {
            return;
        };
        self.frames += 1;
        // 🔴 Wait for a picture before the shutter.
        //
        // The decode is on a worker now, so frame three has nothing to show. A
        // capture taken then says "decoding the first frame" and reports an empty
        // cache, which is true and useless. It gives up after 400 redraws so a
        // broken source still produces a capture of the fault.
        let settled = self.frames > 3 && (self.preview.has_picture() || self.frames > 400);
        if settled && !self.asked_for_the_shot {
            self.asked_for_the_shot = true;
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

/// Every video file in the `media` folder, sorted.
///
/// The folder is looked for next to the current directory and up the ancestors of
/// the executable, because a double click from Explorer starts the program in the
/// folder that holds the exe, not in the project.
fn media_sources() -> Vec<std::path::PathBuf> {
    let Some(dir) = find_media_dir() else {
        return Vec::new();
    };
    let mut found: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e, "mp4" | "mov" | "mkv" | "webm" | "m4v"))
        })
        .collect();
    found.sort();
    found
}

/// Look for a `media` folder near the current directory and near the exe.
fn find_media_dir() -> Option<std::path::PathBuf> {
    let mut roots = vec![std::path::PathBuf::from(".")];
    if let Ok(exe) = std::env::current_exe() {
        roots.extend(exe.ancestors().take(5).map(std::path::Path::to_path_buf));
    }
    roots
        .into_iter()
        .map(|root| root.join("media"))
        .find(|candidate| candidate.is_dir())
}

/// Build the colour bar reference, and read it back.
///
/// It is written into the temporary folder, because it is a tool and not a part
/// of anybody's project.
fn colour_bars() -> Option<vedit_media::MediaInfo> {
    let path = std::env::temp_dir().join("vedit-colour-bars.mp4");
    if !path.exists() {
        if let Err(error) = vedit_media::write_colour_bars(&path, 640, 360) {
            eprintln!("cannot build the colour bars: {error}");
            return None;
        }
    }
    vedit_media::probe(&path).ok()
}

/// A project to look at, built through the command bus like everything else.
///
/// It uses the real files in `media` when there are any. **A timeline of made up
/// names cannot show a picture**, and the picture is the point of this task.
fn demo_project(sources: &[vedit_media::MediaInfo]) -> (Document, String) {
    let mut doc = Document::new(Rational::FPS_30);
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
    let video = doc.tracks()[0].id();
    let text = doc.tracks()[1].id();

    if sources.is_empty() {
        // Nothing to decode. The timeline still draws, and the preview says so.
        for (index, length) in [(0_i64, 22_i64), (1, 41), (2, 18)] {
            report(doc.apply(Cmd::AddClip {
                track: video,
                source: format!("media/missing-{index}.mp4").into(),
                at: Ticks::from_secs(index * 25),
                source_in: Ticks::ZERO,
                source_out: Ticks::from_secs(length),
            }));
        }
        return (
            doc,
            "no video in media/ — the preview has nothing to show".to_owned(),
        );
    }

    let mut at = Ticks::ZERO;
    for info in sources.iter().take(6) {
        report(doc.apply(Cmd::AddClip {
            track: video,
            source: info.path.clone(),
            at,
            source_in: Ticks::ZERO,
            source_out: info.duration,
        }));
        at += info.duration;
    }

    report(doc.apply(Cmd::AddText {
        track: text,
        text: "TITLE CARD".to_owned(),
        at: Ticks::from_secs(1),
        duration: Ticks::from_secs(4),
        style: vedit_core::TextStyle::default(),
    }));

    let status = format!(
        "{} clip(s) from media/ · {}",
        doc.clip_count(),
        label_of(doc.duration())
    );
    (doc, status)
}

impl eframe::App for Editor {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let started = std::time::Instant::now();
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
                    ui.label("S cuts · ctrl+Z undo · wheel zooms · shift+wheel or middle drag pans · 6 / 7 / 0 matrix");
                    ui.separator();
                    let source = self.preview.source().map_or_else(
                        || "no source".to_owned(),
                        |info| {
                            format!(
                                "{} · {}x{}",
                                info.path
                                    .file_name()
                                    .map_or_else(|| "?".into(), |n| n.to_string_lossy()),
                                info.width,
                                info.height
                            )
                        },
                    );
                    ui.label(source);
                    if let Some(matrix) = self.preview.forced() {
                        ui.separator();
                        ui.colored_label(
                            egui::Color32::from_rgb(240, 190, 90),
                            format!("forced {matrix:?}"),
                        );
                    } else if self.preview.colour().is_some_and(|c| !c.declared) {
                        ui.separator();
                        ui.colored_label(egui::Color32::from_rgb(240, 160, 90), "colour guessed");
                    }
                });
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                if let Some(cache) = self.preview.cache() {
                    ui.separator();
                    ui.label(format!(
                        "cache {} frames · {} MB over {} source(s) · {} runs",
                        cache.len(),
                        self.preview.total_bytes() / (1024 * 1024),
                        self.preview.source_count(),
                        cache.stats().runs,
                    ));
                    ui.separator();
                    // 🔴 The number that says whether the scrub is usable.
                    let tint = if self.worst_frame_ms > 33.0 {
                        egui::Color32::from_rgb(235, 110, 100)
                    } else {
                        egui::Color32::from_rgb(120, 190, 130)
                    };
                    ui.colored_label(
                        tint,
                        format!("worst WORK in one redraw {:.1} ms", self.worst_frame_ms),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(match self.preview.source() {
                        Some(_) => "TASK-0202 · one decoded frame",
                        None => "TASK-0202 · no source in media/",
                    });
                });
            });
        });

        let lanes = self.document.tracks().len() as f32;
        let timeline_height = RULER_HEIGHT + lanes * (LANE_HEIGHT + LANE_GAP) + LANE_GAP * 2.0;
        egui::TopBottomPanel::bottom("timeline")
            .exact_height(timeline_height)
            .show(ctx, |ui| self.draw_timeline(ui));

        // 6 and 7 force a colour matrix, 0 goes back to what the file says.
        // A user who can flip between them sees in one second what a paragraph
        // of documentation cannot explain.
        let (cut, undo, redo) = ctx.input(|i| {
            if i.key_pressed(egui::Key::Num6) {
                self.preview.force(Some(ColourMatrix::Bt601));
            } else if i.key_pressed(egui::Key::Num7) {
                self.preview.force(Some(ColourMatrix::Bt709));
            } else if i.key_pressed(egui::Key::Num0) {
                self.preview.force(None);
            }
            let control = i.modifiers.command;
            (
                // `S` is the blade in every editor the user has met.
                i.key_pressed(egui::Key::S) || (control && i.key_pressed(egui::Key::K)),
                control && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                control
                    && (i.key_pressed(egui::Key::Y)
                        || (i.modifiers.shift && i.key_pressed(egui::Key::Z))),
            )
        });
        if cut {
            self.cut_at_the_playhead();
        }
        if undo {
            self.step_back();
        }
        if redo {
            self.step_forward();
        }
        self.preview
            .refresh(ctx, &self.document, self.view.playhead());

        egui::CentralPanel::default().show(ctx, |ui| self.preview.draw(ui));

        self.run_the_screenshot(ctx);
        self.watch_the_frame_time(started);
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
        let input = ui.input(|i| InputForTheTimeline {
            // 🔴 BOTH axes. Holding shift makes the window report the wheel on
            // the HORIZONTAL axis, so a pan that reads only the vertical one can
            // never run. That is why the pan did not exist until 2026-08-17,
            // while the toolbar said it did.
            wheel_x: i.raw_scroll_delta.x,
            wheel_y: i.raw_scroll_delta.y,
            shift: i.modifiers.shift,
            middle_down: i.pointer.button_down(egui::PointerButton::Middle),
            primary_down: i.pointer.primary_down(),
            pointer_moved_by: i.pointer.delta(),
        });

        if response.hovered() {
            let anchor = response
                .hover_pos()
                .map_or(0, |p| (p.x - lane_left).max(0.0) as i64);

            // Pan: the horizontal wheel, or the vertical one with shift held.
            let sideways = if input.wheel_x == 0.0 && input.shift {
                input.wheel_y
            } else {
                input.wheel_x
            };
            if sideways != 0.0 {
                self.view.pan(-(sideways as i64));
            } else if input.wheel_y != 0.0 {
                self.view.wheel_zoom(input.wheel_y, anchor);
            }
        }

        // A drag with the middle button pans. No platform can take this one away
        // by turning it into another axis.
        if input.middle_down && input.pointer_moved_by.x != 0.0 {
            self.view.pan(-(input.pointer_moved_by.x as i64));
        }

        // Only the primary button moves the playhead. A middle drag is a pan.
        if input.primary_down
            && let Some(pos) = response.interact_pointer_pos()
        {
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
