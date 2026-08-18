//! The export panel: two presets, one project, two files.
//!
//! # What this panel exists to prevent
//!
//! An export is the one action of this editor that costs minutes and cannot be
//! undone by looking. `TASK-0303` says it plainly: **a crop that surprises the
//! user after a five minute encode is a bad trade.** So the panel shows, per
//! clip and per aspect, whether the picture fills the canvas or leaves bars, and
//! how much of the source the canvas cuts off. That table is readable before the
//! first frame is drawn.
//!
//! # The export never runs on the UI thread
//!
//! One 10 second export takes about 7 seconds. A window that freezes for 7
//! seconds reads as a crash, and the user kills it. So a worker owns its own
//! headless [`Compositor`] and reports through a channel, and the panel draws
//! whatever has arrived.
//!
//! 🔴 **The worker opens a SECOND GPU device**, next to the one `eframe` holds.
//! That is on purpose: the composite must be the same code the export uses, and
//! `vedit-render` owns it. Measured on 2026-08-17 on Windows: two devices in one
//! process is fine. Under WSL the Vulkan stack is the one that hangs, which is
//! decision `D4` again.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use vedit_core::{Aspect, Document, Rational, Ticks, TrackKind};
use vedit_media::MediaInfo;
use vedit_render::{
    Compositor, EXPORT_RATES, Encoder, ExportSettings, export_document, frame_count, output_name,
    place, preset_for, tag_of,
};

/// What the worker says while it runs.
enum Update {
    /// One aspect started, and holds this many frames.
    Started { aspect: Aspect, total: u64 },
    /// One aspect advanced.
    Progress { done: u64, total: u64 },
    /// One aspect finished, well or badly.
    Finished { line: String, ok: bool },
    /// Every aspect finished.
    Ended,
}

/// One line of the pre-flight table.
pub struct Preflight {
    /// The file, as the timeline names it.
    pub name: String,
    /// What the clip does with the space it does not fill.
    pub fit: String,
    /// Which part of the source it shows, or `whole` when it shows all of it.
    ///
    /// 🔑 **It sits next to the fit because the two work on the same picture and
    /// a person has to read them together.** The crop chooses the region; the fit
    /// decides what happens to the space that region does not fill.
    pub crop: String,
    /// One reading per aspect, in the order of [`Aspect::ALL`].
    pub per_aspect: Vec<String>,
}

/// A crop in words, for the pre-flight table.
///
/// It reads as percentages, because the field is normalized and a person reading
/// a table thinks in "the middle half", not in 0.25 to 0.75.
fn crop_reading(clip: &vedit_core::Clip) -> String {
    let mut per_aspect: Vec<String> = Vec::new();
    for aspect in Aspect::ALL {
        let crop = clip.crop_for(aspect);
        if !crop.is_whole() {
            per_aspect.push(format!(
                "{}: {:.0}% x {:.0}% at {:.0}%,{:.0}%",
                tag_of(aspect),
                crop.width() * 100.0,
                crop.height() * 100.0,
                crop.x() * 100.0,
                crop.y() * 100.0
            ));
        }
    }
    if per_aspect.is_empty() {
        "whole".to_owned()
    } else {
        per_aspect.join(" · ")
    }
}

/// The panel and the job it watches.
pub struct ExportPanel {
    /// Whether the panel is on screen.
    pub open: bool,
    /// Where the files go. The aspect is added to this base.
    base: PathBuf,
    /// `None` asks [`Encoder::preferred`] on the worker.
    encoder: Option<Encoder>,
    /// How much of the timeline to write. `None` writes all of it.
    limit_seconds: Option<i64>,
    /// The rate the file carries. `None` follows the project timebase.
    ///
    /// 🔑 **This is NOT the project timebase.** The user edits on one grid and
    /// publishes on another: 30 for a cut, 60 for YouTube, one project.
    rate: Option<Rational>,
    /// Which aspects the next run writes.
    wanted: Vec<Aspect>,
    /// The running job, when there is one.
    job: Option<Receiver<Update>>,
    /// What the running aspect is doing.
    progress: Option<(Aspect, u64, u64)>,
    /// What finished, newest last.
    log: Vec<(String, bool)>,
}

impl Default for ExportPanel {
    fn default() -> Self {
        Self {
            open: false,
            base: PathBuf::from("exports/cut.mp4"),
            encoder: None,
            limit_seconds: None,
            rate: None,
            wanted: Aspect::ALL.to_vec(),
            job: None,
            progress: None,
            log: Vec::new(),
        }
    }
}

impl ExportPanel {
    /// Whether a job is running right now.
    #[must_use]
    pub const fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    /// Where the files go, before the aspect is added.
    pub fn set_base(&mut self, base: PathBuf) {
        self.base = base;
    }

    /// How much of the timeline the next run writes.
    pub const fn set_limit(&mut self, seconds: Option<i64>) {
        self.limit_seconds = seconds;
    }

    /// Start the job the button would start.
    ///
    /// 🔑 **This exists so a headless run can take the SAME path the user
    /// clicks.** A worker that only ever runs behind a mouse is a worker nobody
    /// tested. `--export-now` calls this and the capture shows the result.
    pub fn start_now(&mut self, document: &Document) {
        if !self.is_busy() {
            self.start(document);
        }
    }

    /// What finished, as the panel prints it.
    #[must_use]
    pub fn lines(&self) -> &[(String, bool)] {
        &self.log
    }

    /// Read whatever the worker sent, and report whether the window must redraw.
    pub fn poll(&mut self) -> bool {
        let Some(channel) = self.job.as_ref() else {
            return false;
        };
        let mut moved = false;
        loop {
            match channel.try_recv() {
                Ok(Update::Started { aspect, total }) => {
                    self.progress = Some((aspect, 0, total));
                    moved = true;
                }
                Ok(Update::Progress { done, total }) => {
                    if let Some(state) = self.progress.as_mut() {
                        state.1 = done;
                        state.2 = total;
                    }
                    moved = true;
                }
                Ok(Update::Finished { line, ok }) => {
                    self.log.push((line, ok));
                    self.progress = None;
                    moved = true;
                }
                Ok(Update::Ended) => {
                    self.job = None;
                    self.progress = None;
                    return true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return moved,
                // The worker died without saying goodbye. Do not hang the panel.
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.job = None;
                    self.progress = None;
                    return true;
                }
            }
        }
    }

    /// Draw the panel.
    pub fn draw(&mut self, ui: &mut egui::Ui, document: &Document, sources: &[MediaInfo]) {
        ui.heading("Export");
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            ui.label("base");
            let mut text = self.base.to_string_lossy().into_owned();
            if ui.text_edit_singleline(&mut text).changed() {
                self.base = PathBuf::from(text);
            }
        });
        ui.small("the aspect is added to this name");
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.label("aspects");
            for aspect in Aspect::ALL {
                let mut on = self.wanted.contains(&aspect);
                if ui.checkbox(&mut on, tag_of(aspect)).changed() {
                    self.wanted.retain(|a| *a != aspect);
                    if on {
                        self.wanted.push(aspect);
                    }
                    // Keep 16:9 first, always. The order is the order of the files.
                    self.wanted.sort_unstable();
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label("encoder");
            let label = self
                .encoder
                .map_or_else(|| "auto".to_owned(), |e| e.to_string());
            egui::ComboBox::from_id_salt("encoder")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.encoder, None, "auto");
                    for encoder in Encoder::ALL {
                        ui.selectable_value(&mut self.encoder, Some(encoder), encoder.as_ffmpeg());
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("fps");
            let label = self.rate.map_or_else(
                || format!("project ({})", document.timebase()),
                |rate| rate.to_string(),
            );
            egui::ComboBox::from_id_salt("rate")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.rate, None, "project");
                    for rate in EXPORT_RATES {
                        ui.selectable_value(&mut self.rate, Some(rate), rate.to_string());
                    }
                });
            // Anything the list does not hold. The user types it.
            //
            // 🔑 It starts at the rate in force, not at zero. A field that reads
            // `custom 0` next to a rate of 30 states a number that is not true.
            let effective = self.rate_for(document);
            let mut typed = (effective.num + effective.den / 2) / effective.den.max(1);
            if ui
                .add(
                    egui::DragValue::new(&mut typed)
                        .range(1..=240)
                        .prefix("custom "),
                )
                .changed()
            {
                self.rate = Some(Rational::of(typed, 1));
            }
        });

        ui.horizontal(|ui| {
            let mut whole = self.limit_seconds.is_none();
            if ui.checkbox(&mut whole, "whole timeline").changed() {
                self.limit_seconds = if whole { None } else { Some(10) };
            }
            if let Some(seconds) = self.limit_seconds.as_mut() {
                ui.add(egui::DragValue::new(seconds).range(1..=3600).suffix(" s"));
            }
        });

        ui.add_space(8.0);
        ui.separator();

        // 🔴 The table that pays for this panel. It reads BEFORE the encode.
        ui.label("what each clip does on each canvas");
        let rows = preflight(document, sources);
        if rows.is_empty() {
            ui.small("no video clip on the timeline");
        }
        egui::Grid::new("preflight").striped(true).show(ui, |ui| {
            ui.strong("clip");
            ui.strong("fit");
            ui.strong("crop");
            for aspect in Aspect::ALL {
                ui.strong(tag_of(aspect));
            }
            ui.end_row();
            for row in &rows {
                ui.label(&row.name);
                ui.label(&row.fit);
                // A crop is a choice the user made, so it is stated, not warned
                // about. The warning colour belongs to what the ENCODE will cut.
                if row.crop == "whole" {
                    ui.weak(&row.crop);
                } else {
                    ui.label(&row.crop);
                }
                for reading in &row.per_aspect {
                    // A cut is the thing a person must see before the encode.
                    if reading.starts_with("crops") {
                        ui.colored_label(egui::Color32::from_rgb(240, 190, 90), reading);
                    } else {
                        ui.label(reading);
                    }
                }
                ui.end_row();
            }
        });

        ui.add_space(8.0);
        ui.separator();

        let rate = self.rate_for(document);
        let frames = frame_count(self.limited_duration(document), rate);
        ui.small(format!("{frames} frame(s) per file at {rate}"));

        let ready = !self.wanted.is_empty() && frames > 0 && !self.is_busy();
        if ui
            .add_enabled(
                ready,
                egui::Button::new(format!("Export {} file(s)", self.wanted.len())),
            )
            .clicked()
        {
            self.start(document);
        }

        if let Some((aspect, done, total)) = self.progress {
            ui.add_space(4.0);
            let share = if total == 0 {
                0.0
            } else {
                done as f32 / total as f32
            };
            ui.add(
                egui::ProgressBar::new(share).text(format!("{} {done}/{total}", tag_of(aspect))),
            );
        }

        if !self.log.is_empty() {
            ui.add_space(6.0);
            ui.separator();
            for (line, ok) in &self.log {
                let tint = if *ok {
                    egui::Color32::from_rgb(120, 190, 130)
                } else {
                    egui::Color32::from_rgb(235, 110, 100)
                };
                ui.colored_label(tint, line);
            }
        }
    }

    /// The rate the next run writes, which falls back to the project grid.
    fn rate_for(&self, document: &Document) -> Rational {
        self.rate.unwrap_or_else(|| document.timebase())
    }

    /// How much of the timeline the next run writes.
    fn limited_duration(&self, document: &Document) -> Ticks {
        match self.limit_seconds {
            Some(seconds) => Ticks(document.duration().0.min(Ticks::from_secs(seconds).0)),
            None => document.duration(),
        }
    }

    /// Hand one copy of the project to a worker and let it write every file.
    ///
    /// 🔑 **The worker gets ONE clone of the document, before the first file.**
    /// That is what "no edit between the two exports" means in code: the second
    /// aspect cannot read a project the first one did not.
    fn start(&mut self, document: &Document) {
        let (sender, receiver) = channel();
        let project = document.clone();
        let aspects = self.wanted.clone();
        let base = self.base.clone();
        let encoder = self.encoder;
        let limit = self.limit_seconds.map(Ticks::from_secs);
        let rate = self.rate_for(document);

        if let Some(parent) = base.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }

        let spawned = std::thread::Builder::new()
            .name("vedit-export".to_owned())
            .spawn(move || run_the_job(&project, &aspects, &base, encoder, limit, rate, &sender));
        match spawned {
            Ok(_) => {
                self.log.clear();
                self.job = Some(receiver);
            }
            Err(error) => self
                .log
                .push((format!("cannot start the export worker: {error}"), false)),
        }
    }
}

/// Write every asked aspect, in order, from one project.
fn run_the_job(
    document: &Document,
    aspects: &[Aspect],
    base: &std::path::Path,
    encoder: Option<Encoder>,
    limit: Option<Ticks>,
    rate: Rational,
    sender: &Sender<Update>,
) {
    let compositor = match Compositor::new() {
        Ok(compositor) => compositor,
        Err(error) => {
            let _ = sender.send(Update::Finished {
                line: format!("no GPU for the export: {error}"),
                ok: false,
            });
            let _ = sender.send(Update::Ended);
            return;
        }
    };
    let encoder = encoder.unwrap_or_else(Encoder::preferred);

    for aspect in aspects {
        let output = output_name(base, *aspect);
        let mut settings = ExportSettings::new(document, *aspect, encoder, output.clone());
        if let Some(limit) = limit {
            settings.limit = Some(limit);
        }
        settings.fps = rate;
        let total = frame_count(
            limit.map_or_else(
                || document.duration(),
                |l| Ticks(document.duration().0.min(l.0)),
            ),
            settings.fps,
        );
        let _ = sender.send(Update::Started {
            aspect: *aspect,
            total,
        });

        let started = std::time::Instant::now();
        let report = export_document(document, &compositor, &settings, |done, total| {
            let _ = sender.send(Update::Progress { done, total });
        });
        let line = match report {
            Ok(report) if report.black_frames == report.frames => format!(
                "{} · EVERY FRAME IS BLACK · {} frames · {}",
                tag_of(*aspect),
                report.frames,
                report.path.display()
            ),
            Ok(report) => format!(
                "{} · {} frames at {} · {} black · {} · {:.1} s · {} · {}",
                tag_of(*aspect),
                report.frames,
                report.fps,
                report.black_frames,
                report.sound.as_ref().map_or_else(
                    || "SILENT".to_owned(),
                    |sound| format!("sound {} Hz", sound.rate)
                ),
                started.elapsed().as_secs_f32(),
                report.encoder,
                report.path.display()
            ),
            Err(error) => format!("{} · {error}", tag_of(*aspect)),
        };
        let ok = line.contains(" black · ");
        let _ = sender.send(Update::Finished { line, ok });
    }
    let _ = sender.send(Update::Ended);
}

/// One row per video clip: what it does on each canvas.
///
/// 🔑 **This is arithmetic over [`place`], the same function the export calls.**
/// A panel that guessed with its own maths would be right until the day it was
/// not, and it would be wrong exactly where nobody looks.
#[must_use]
pub fn preflight(document: &Document, sources: &[MediaInfo]) -> Vec<Preflight> {
    let mut rows = Vec::new();
    for track in document.tracks() {
        if track.kind() != TrackKind::Video {
            continue;
        }
        for clip in track.clips() {
            let Some(path) = clip.path() else {
                // A text clip carries no picture. TASK-0302 skips it too.
                continue;
            };
            let name = path
                .file_name()
                .map_or_else(|| "clip".to_owned(), |n| n.to_string_lossy().into_owned());
            let Some(info) = sources.iter().find(|info| info.path == path) else {
                rows.push(Preflight {
                    name,
                    fit: format!("{:?}", clip.fit()),
                    crop: crop_reading(clip),
                    per_aspect: Aspect::ALL
                        .iter()
                        .map(|_| "not probed".to_owned())
                        .collect(),
                });
                continue;
            };

            let per_aspect = Aspect::ALL
                .iter()
                .map(|aspect| {
                    let canvas = preset_for(*aspect);
                    let placed = place(
                        (info.width, info.height),
                        canvas,
                        clip.fit(),
                        clip.transform_for(*aspect),
                        clip.crop_for(*aspect),
                    );
                    reading_of(placed, canvas)
                })
                .collect();
            rows.push(Preflight {
                name,
                fit: format!("{:?}", clip.fit()),
                crop: crop_reading(clip),
                per_aspect,
            });
        }
    }
    rows
}

/// What a placement does to a canvas, in words a person can act on.
fn reading_of(placed: vedit_render::Placement, canvas: (u32, u32)) -> String {
    let (width, height) = (canvas.0 as f32, canvas.1 as f32);
    if placed.letterboxes(canvas) {
        return "bars".to_owned();
    }
    // It fills. How much of the picture falls off the edge?
    let across = ((placed.width - width) / placed.width.max(1.0) * 100.0).max(0.0);
    let down = ((placed.height - height) / placed.height.max(1.0) * 100.0).max(0.0);
    let cut = across.max(down);
    if cut < 1.0 {
        "exact".to_owned()
    } else {
        format!("crops {cut:.0}%")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vedit_render::Placement;

    fn placement(width: f32, height: f32) -> Placement {
        Placement {
            centre_x: 960.0,
            centre_y: 540.0,
            width,
            height,
            rotation_deg: 0.0,
            opacity: 1.0,
            crop: vedit_core::Crop::WHOLE,
        }
    }

    #[test]
    fn a_picture_that_matches_the_canvas_reads_exact() {
        assert_eq!(reading_of(placement(1920.0, 1080.0), (1920, 1080)), "exact");
    }

    #[test]
    fn a_picture_smaller_than_the_canvas_reads_bars() {
        assert_eq!(reading_of(placement(1600.0, 900.0), (1920, 1080)), "bars");
    }

    /// 🔴 The number the panel exists for: what the canvas cuts off.
    #[test]
    fn a_picture_wider_than_the_canvas_reports_what_falls_off() {
        // A 1418x754 source under Cover on 1920x1080 is drawn 2031 wide.
        assert_eq!(
            reading_of(placement(2031.0, 1080.0), (1920, 1080)),
            "crops 5%"
        );
        // The tall canvas cuts far more of the same source.
        assert_eq!(
            reading_of(placement(3612.0, 1920.0), (1080, 1920)),
            "crops 70%"
        );
    }
}
