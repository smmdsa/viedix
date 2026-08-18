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

mod export_panel;
mod preview;
mod timeline;
mod trace;
mod transport;

use eframe::egui;
use export_panel::ExportPanel;
use preview::Preview;
use timeline::{TimelineView, label_of};
use transport::Transport;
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
    let mut show_export = false;
    let mut play_on_start = false;
    let mut export_now = false;
    let mut export = None;
    let mut aspects = vec![vedit_core::Aspect::Landscape];
    let mut seconds = None;
    let mut seconds_count = None;
    let mut repeat = 1_usize;
    let mut probe_only = None;
    let mut encoder = None;
    let mut fps = None;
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
            // `--export <path>` composites the timeline into a file and quits.
            // No window opens. The GPU still runs, so this needs the toolchain
            // that decision `D4` names for anything that touches a driver.
            "--export" => match args.next() {
                Some(path) => export = Some(std::path::PathBuf::from(path)),
                None => {
                    eprintln!("--export needs a path. Try: --export out.mp4");
                    std::process::exit(2);
                }
            },
            "--aspect" => match args.next().as_deref() {
                Some("16:9") => aspects = vec![vedit_core::Aspect::Landscape],
                Some("9:16") => aspects = vec![vedit_core::Aspect::Portrait],
                // 🔑 `both` is the sprint in one word: two files, one project,
                // no edit in between.
                Some("both") => aspects = vedit_core::Aspect::ALL.to_vec(),
                _ => {
                    eprintln!("--aspect takes 16:9, 9:16 or both");
                    std::process::exit(2);
                }
            },
            "--seconds" => match args.next().and_then(|s| s.parse::<i64>().ok()) {
                Some(count) if count > 0 => {
                    seconds = Some(Ticks::from_secs(count));
                    seconds_count = Some(count);
                }
                _ => {
                    eprintln!("--seconds needs whole seconds above zero. Try: --seconds 10");
                    std::process::exit(2);
                }
            },
            // 🔑 `TASK-0401`: the export rate is a setting, not the project
            // timebase. `--fps 60` writes a 60 fps file from a 30 fps project.
            "--fps" => match args.next().as_deref().and_then(vedit_render::parse_rate) {
                Some(rate) => fps = Some(rate),
                None => {
                    eprintln!(
                        "--fps takes a rate: 24, 25, 30, 50, 60, a fraction like \
                         30000/1001, or 29.97"
                    );
                    std::process::exit(2);
                }
            },
            "--encoder" => match args.next().as_deref() {
                Some("nvenc") => encoder = Some(vedit_render::Encoder::Nvenc),
                Some("x264") => encoder = Some(vedit_render::Encoder::X264),
                Some("auto") => encoder = None,
                _ => {
                    eprintln!("--encoder takes nvenc, x264 or auto");
                    std::process::exit(2);
                }
            },
            // 🔑 Repeat the sources to build a LONG timeline. A sync fault of
            // two frames is invisible in the first second and obvious after two
            // minutes, and `media/` holds 15 seconds. `TASK-0304` asks the user
            // to watch two minutes, so the demo project must be able to reach it.
            "--repeat" => match args.next().and_then(|s| s.parse::<usize>().ok()) {
                Some(times) if times > 0 => repeat = times,
                _ => {
                    eprintln!("--repeat needs a whole count above zero. Try: --repeat 9");
                    std::process::exit(2);
                }
            },
            // 🔑 `--probe` asks OUR probe what a file is, and prints the
            // evidence behind the VFR flag. `TASK-0208` needs it: a flag that
            // nobody can run against a real file cannot be checked.
            "--probe" => probe_only = Some(args.next().map(std::path::PathBuf::from)),
            // Cut once at the playhead before the shutter, so a capture can show
            // the timeline on each side of a cut.
            "--cut" => cut_on_start = true,
            // Open the export panel at start, so a capture can show it.
            "--show-export" => show_export = true,
            // 🔑 Press play at start. With `--screenshot` the shutter waits for
            // the playhead to pass one second, so the capture PROVES the clock
            // ran, instead of proving that a button was drawn.
            "--play" => play_on_start = true,
            // Open the panel AND press its button. The capture then proves the
            // worker path, not just the drawing of it.
            "--export-now" => {
                show_export = true;
                export_now = true;
            }
            "--matrix" => match args.next().as_deref() {
                Some("601") => matrix = Some(ColourMatrix::Bt601),
                Some("709") => matrix = Some(ColourMatrix::Bt709),
                _ => {
                    eprintln!("--matrix takes 601 or 709");
                    std::process::exit(2);
                }
            },
            // 🔑 It takes a FRACTION, and that is not a nicety. `TASK-0705` is a
            // defect that lives in the last 3 frames of a clip, 0,114 s wide.
            // A flag in whole seconds cannot park a playhead inside it, so the
            // defect could not be reproduced from the command line at all.
            "--playhead" => match args.next().as_deref().and_then(seconds_to_ticks) {
                Some(at) => playhead = at,
                None => {
                    eprintln!("--playhead needs seconds, whole or not. Try: --playhead 30.95");
                    std::process::exit(2);
                }
            },
            other => {
                eprintln!(
                    "unknown argument {other}. Use --screenshot <path>, --export <path>, \
                     --aspect <16:9|9:16|both>, --seconds <n>, --fps <n>, \
                     --encoder <nvenc|x264|auto>, \
                     --playhead <s>, --matrix <601|709>, --repeat <n>, --play, \
                     --probe [path], --show-export, --export-now or --cut"
                );
                std::process::exit(2);
            }
        }
    }

    if let Some(path) = probe_only {
        std::process::exit(run_the_probe(path.as_deref()));
    }

    // The panel needs the base too, and the branch below moves `export`.
    let panel_base = export
        .clone()
        .unwrap_or_else(|| std::path::PathBuf::from("exports/cut.mp4"));

    // 🔴 `--export-now` opens a WINDOW and presses the panel button. It reuses
    // `--export` for the base name only, so it must not take the headless path.
    if let Some(path) = export.filter(|_| !export_now) {
        std::process::exit(run_the_export(
            &path,
            &aspects,
            seconds,
            encoder,
            fps,
            cut_on_start,
            repeat,
        ));
    }

    // 🔴 Pick the backends by hand, and leave OpenGL out.
    //
    // Measured on 2026-08-16 under WSL2 and WSLg: the automatic choice and an
    // explicit `gl` both fail with `Device(Lost)`. Vulkan works. Keeping DX12 in
    // the list means the Windows native build still picks the right one there.
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = if cfg!(target_os = "windows") {
            wgpu::Backends::DX12
        } else if cfg!(target_os = "macos") {
            wgpu::Backends::METAL
        } else {
            wgpu::Backends::VULKAN
        };
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([720.0, 420.0])
            .with_title("vedit — timeline"),
        wgpu_options,
        ..Default::default()
    };
    // 🔴 The trace starts BEFORE the window, so the startup cost is in the same
    // file as the shutdown cost. `TASK-0703`: the user reports the window hangs
    // on close, and the only way to name the step is to time every one of them.
    trace::init();
    trace::mark("arguments read — asking eframe for a window and a GPU");
    let result = eframe::run_native(
        "vedit",
        options,
        Box::new(move |cc| {
            // 🔑 The gap since the mark above belongs to winit and wgpu: the
            // window, the adapter and the device. Nothing in this repo runs in it.
            trace::mark("window and GPU are ready — building the editor");
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(Editor::new(Startup {
                shot: shot.clone(),
                playhead,
                matrix,
                cut: cut_on_start,
                play: play_on_start,
                repeat,
                show_export,
                export_now: export_now.then(|| (panel_base.clone(), seconds_count)),
            })))
        }),
    );
    // 🔑 The gap between the last line of the editor and THIS one is `eframe`
    // and `wgpu` tearing down. Nothing in this repo runs in it, so a long gap
    // here points at the graphics device and not at our threads.
    trace::mark("eframe::run_native returned");
    trace::mark("main returns");
    println!("trace written to {}", trace::path().display());
    result
}

/// Read a position in seconds, whole or decimal, into exact ticks.
///
/// 🔴 **It never builds an `f64`.** `CLAUDE.md` keeps floats off the timeline, and
/// a command line flag is not an exception: the number it produces IS a timeline
/// position. `30.95` becomes 2 785 500 ticks by integer arithmetic.
///
/// It reads at most six digits of a fraction, padded to that width, so the divisor
/// is a constant and the digit count cannot change the answer.
fn seconds_to_ticks(text: &str) -> Option<Ticks> {
    let text = text.trim();
    if text.is_empty() || text.starts_with('-') {
        return None;
    }
    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    if !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits: String = frac.chars().take(6).collect();
    let millionths: i64 = if digits.is_empty() {
        0
    } else {
        format!("{digits:0<6}").parse().ok()?
    };
    let seconds = whole.checked_mul(vedit_core::TICKS_PER_SECOND)?;
    Some(Ticks(
        seconds + millionths * vedit_core::TICKS_PER_SECOND / 1_000_000,
    ))
}

/// Print what a file IS, with the evidence behind every flag.
///
/// 🔴 **The VFR flag is the reason this exists.** `CLAUDE.md` names a variable
/// frame rate as one of the traps of this project, and the probe answers it by
/// measuring the real spacing of the packets instead of reading the header. A
/// flag nobody can run against their own file is a flag nobody can check.
///
/// With no path it reads every file in `media/`.
///
/// Returns the process exit code.
fn run_the_probe(path: Option<&std::path::Path>) -> i32 {
    let files: Vec<std::path::PathBuf> = match path {
        Some(one) => vec![one.to_path_buf()],
        None => media_sources(),
    };
    if files.is_empty() {
        eprintln!("nothing to probe. Put a file in media/, or name one: --probe take.mp4");
        return 1;
    }

    let mut worst = 0;
    for file in files {
        println!("{}", file.display());
        let info = match vedit_media::probe(&file) {
            Ok(info) => info,
            Err(error) => {
                eprintln!("  {error}");
                worst = 1;
                continue;
            }
        };
        println!(
            "  {}x{} · {} · declared {} · average {} · MEASURED {}{}",
            info.width,
            info.height,
            info.pixel_format,
            info.declared_frame_rate,
            info.average_frame_rate,
            info.measured_frame_rate(),
            // A turn changes the shape a decode hands back. Say so, or the size
            // above looks like it disagrees with every other tool.
            if info.rotation == 0 {
                String::new()
            } else {
                format!(
                    " · TURNED {} deg (the size above is after the turn)",
                    info.rotation
                )
            }
        );
        println!(
            "  duration {} · video {} · audio {}",
            label_of(info.duration),
            label_of(info.video_duration),
            if info.has_audio {
                info.sample_rate
                    .map_or_else(|| "yes".to_owned(), |rate| format!("{rate} Hz"))
            } else {
                "none".to_owned()
            }
        );
        println!(
            "  colour {} / {}",
            info.color_space.as_deref().unwrap_or("NOT DECLARED"),
            info.color_range.as_deref().unwrap_or("NOT DECLARED")
        );

        // 🔑 The flag AND its evidence. A bare boolean cannot be argued with.
        let vfr = info.vfr;
        let share = if vfr.median_gap.0 > 0 {
            vfr.max_deviation.0 as f32 / vfr.median_gap.0 as f32 * 100.0
        } else {
            0.0
        };
        println!(
            "  VFR: {} · median gap {:.2} ms · worst deviation {:.2} ms ({share:.1}%) · {} gap(s) measured",
            if vfr.is_vfr { "YES" } else { "no" },
            vfr.median_gap.to_seconds_f64() * 1000.0,
            vfr.max_deviation.to_seconds_f64() * 1000.0,
            vfr.samples
        );
        if vfr.samples == 0 {
            println!("  too few frames to measure. The flag says nothing here");
        }
    }
    worst
}

/// Composite the demo project into a file, with no window.
///
/// 🔴 **This is the one path in the app that produces an artifact nobody can
/// check on screen.** It prints the numbers a person needs to judge it: the size,
/// the rate, the encoder, the frame count, and how many of those frames were
/// black. A silent success here can be ten seconds of black.
///
/// 🔑 **`path` is the BASE, never the output.** `vedit_render::output_name` adds
/// the aspect, so `--export exports/cut.mp4 --aspect both` writes
/// `cut-16x9.mp4` and `cut-9x16.mp4`. One rule for one run and for two.
///
/// Returns the process exit code.
fn run_the_export(
    path: &std::path::Path,
    aspects: &[vedit_core::Aspect],
    seconds: Option<Ticks>,
    encoder: Option<vedit_render::Encoder>,
    fps: Option<Rational>,
    cut_on_start: bool,
    repeat: usize,
) -> i32 {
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
    let (mut document, status) = demo_project(&probed, repeat);
    println!("{status}");
    if cut_on_start {
        let at = document.duration();
        let at = Ticks(at.0 / 2);
        if let Some((clip, _)) = preview::clip_under(&document, at) {
            let id = clip.id();
            let _ = document.apply(Cmd::SplitClip { clip: id, at });
        }
    }

    let compositor = match vedit_render::Compositor::new() {
        Ok(compositor) => compositor,
        Err(error) => {
            eprintln!("the export cannot open a GPU: {error}");
            return 1;
        }
    };
    println!("gpu: {}", compositor.adapter());

    let encoder = encoder.unwrap_or_else(vedit_render::Encoder::preferred);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!("cannot make {}: {error}", parent.display());
        return 1;
    }

    // 🔴 ONE document, every aspect. The loop never touches the project, so the
    // second file cannot read an edit the first one did not. That is the whole
    // promise of the sprint, and it is a `&` and not a `&mut`.
    let mut worst = 0;
    for aspect in aspects {
        let output = vedit_render::output_name(path, *aspect);
        let mut settings =
            vedit_render::ExportSettings::new(&document, *aspect, encoder, output.clone());
        if let Some(limit) = seconds {
            settings = settings.limited_to(limit);
        }
        // The rate the user asked for, or the grid the project edits on.
        if let Some(rate) = fps {
            settings.fps = rate;
        }
        println!(
            "export: {}x{} at {} with {} -> {}",
            settings.size.0,
            settings.size.1,
            settings.fps,
            settings.encoder,
            output.display()
        );

        let started = std::time::Instant::now();
        let mut last = 0_u64;
        let report =
            vedit_render::export_document(&document, &compositor, &settings, |done, total| {
                // One line every 30 frames. A line per frame drowns the numbers
                // that matter at the end.
                if done - last >= 30 || done == total {
                    last = done;
                    print!("\r  {done}/{total} frames");
                    let _ = std::io::Write::flush(&mut std::io::stdout());
                }
            });
        println!();

        match report {
            Ok(report) => {
                let sound = report.sound.as_ref().map_or_else(
                    || "SILENT".to_owned(),
                    |sound| {
                        format!(
                            "{} span(s) at {} Hz",
                            sound.spans + sound.silent_sources,
                            sound.rate
                        )
                    },
                );
                println!(
                    "wrote {} · {} frame(s) · {} black · sound: {sound} · {:.1} s · {}",
                    report.path.display(),
                    report.frames,
                    report.black_frames,
                    started.elapsed().as_secs_f32(),
                    report.encoder
                );
                if report.black_frames == report.frames {
                    eprintln!(
                        "WARNING: every frame is black. The file plays and shows nothing. \
                         Check that media/ holds the sources the timeline names"
                    );
                    worst = 1;
                }
            }
            Err(error) => {
                eprintln!("{error}");
                worst = 1;
            }
        }
    }
    worst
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
    /// Play, pause and stop.
    transport: Transport,
    /// Whether this run must press play by itself.
    play_on_start: bool,
    /// Whether it pressed it already.
    play_started: bool,
    /// The export panel and the job it watches.
    export: ExportPanel,
    /// Whether this run must press the export button by itself.
    export_now: bool,
    /// Whether it pressed it already.
    export_started: bool,
    /// What every source of the project IS. The export panel reads the sizes.
    probed: Vec<vedit_media::MediaInfo>,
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
    /// Whether the close was already traced. `close_requested` stays true for
    /// every redraw after the click, and a mark per redraw would bury the gap.
    close_traced: bool,
    /// Whether the shutter has been pressed already.
    asked_for_the_shot: bool,
}

/// What one launch of the window was asked to do.
///
/// 🔑 **One struct, not eight arguments.** Every flag here exists to let a
/// headless run take the same path a person takes: press play, press export,
/// press the shutter. A list of eight positional booleans is where the wrong one
/// gets passed and nobody notices.
struct Startup {
    shot: Option<std::path::PathBuf>,
    playhead: Ticks,
    matrix: Option<ColourMatrix>,
    cut: bool,
    play: bool,
    repeat: usize,
    show_export: bool,
    export_now: Option<(std::path::PathBuf, Option<i64>)>,
}

impl Editor {
    fn new(startup: Startup) -> Self {
        let Startup {
            shot,
            playhead,
            matrix,
            cut: cut_on_start,
            play: play_on_start,
            repeat,
            show_export,
            export_now,
        } = startup;
        // Probe once, here. Every later reader takes the answer from this list,
        // so no probe ever runs on the UI thread.
        let probed: Vec<vedit_media::MediaInfo> = media_sources()
            .iter()
            .filter_map(|path| {
                let answer = vedit_media::probe(path);
                trace::mark(&format!(
                    "  probed {}",
                    path.file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                ));
                match answer {
                    Ok(info) => Some(info),
                    Err(error) => {
                        eprintln!("cannot read {}: {error}", path.display());
                        None
                    }
                }
            })
            .collect();
        let (document, status) = demo_project(&probed, repeat);
        trace::mark("  project built");
        // The scrub steps on the project grid, not on what a file declares.
        let grid = document.timebase();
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
            close_traced: false,
            transport: Transport::default(),
            play_on_start,
            play_started: false,
            export: {
                let mut panel = ExportPanel::default();
                panel.open = show_export;
                if let Some((base, limit)) = export_now.clone() {
                    panel.set_base(base);
                    panel.set_limit(limit);
                }
                panel
            },
            export_now: export_now.is_some(),
            export_started: false,
            probed: probed.clone(),
            preview: {
                let bars = colour_bars();
                trace::mark("  colour bars located");
                let mut preview = Preview::new(probed, bars, grid);
                preview.force(matrix);
                trace::mark("  preview built (one cache and one worker per source)");
                preview
            },
        };
        if cut_on_start {
            editor.cut_at_the_playhead();
        }
        trace::mark("editor built — eframe takes over");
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

    /// Move the playhead while the transport runs.
    ///
    /// 🔴 **It asks the transport where the playhead IS, and never adds a step.**
    /// The transport measures from the moment play started, so the clock cannot
    /// drift however slow or fast the window redraws.
    fn run_the_transport(&mut self, ctx: &egui::Context) {
        let duration = self.document.duration();
        let Some(at) = self.transport.position(duration) else {
            return;
        };
        self.view.set_playhead(at);
        if transport::Transport::reached_the_end(at, duration) {
            // The end is a pause, not a stop. A stop would throw the user back to
            // where they pressed play, and they just watched to the end on purpose.
            self.transport.pause();
            self.status = format!("end of the timeline at {}", label_of(duration));
            return;
        }
        // Nothing else wakes the window while it plays.
        ctx.request_repaint();
    }

    /// Play, or hold.
    fn toggle_play(&mut self) {
        if self.transport.is_playing() {
            self.transport.pause();
            self.status = format!("paused at {}", label_of(self.view.playhead()));
            return;
        }
        // Playing from the end starts again from the beginning, or the button
        // would do nothing at all.
        let at = if transport::Transport::reached_the_end(
            self.view.playhead(),
            self.document.duration(),
        ) {
            Ticks::ZERO
        } else {
            self.view.playhead()
        };
        self.view.set_playhead(at);
        self.transport.play(at);
        self.status = format!("playing from {}", label_of(at));
    }

    /// Halt, and go back to where play began.
    fn stop_playing(&mut self) {
        let back = self.transport.stop();
        self.view.set_playhead(back);
        self.status = format!("stopped at {}", label_of(back));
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
        // 🔴 And wait for the export too, when this run presses the button.
        // A capture taken mid job shows a progress bar and proves nothing about
        // the file the job writes.
        let exported = !self.export_now || (self.export_started && !self.export.is_busy());
        // And wait for the clock to have RUN, when this run presses play. A
        // capture taken on the first frame shows a playhead that has not moved.
        let played = !self.play_on_start || self.view.playhead().0 >= Ticks::SECOND.0;
        let settled = settled && exported && played;
        if settled && !self.asked_for_the_shot {
            self.asked_for_the_shot = true;
            // Say on the terminal what the panel says on screen. A capture is
            // read by an eye; this line is read by a script.
            for (line, ok) in self.export.lines() {
                println!("panel: {}{line}", if *ok { "" } else { "FAILED · " });
            }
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
fn demo_project(sources: &[vedit_media::MediaInfo], repeat: usize) -> (Document, String) {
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
    for _ in 0..repeat.max(1) {
        for info in sources.iter().take(6) {
            // 🔴 `TASK-0402`: the grid follows the FASTEST source, and it comes
            // from `measured_frame_rate`, never from `declared_frame_rate`. A
            // phone capture declares 90000 fps, and the document refuses that
            // number instead of jumping the project to 60.
            //
            // It runs before the clip lands, so the clip sits on the grid it
            // will be edited on. `raise_timebase_to` answers `None` once the
            // grid already fits, so the repeat loop costs nothing.
            if let Some(raise) = doc.raise_timebase_to(info.measured_frame_rate()) {
                report(doc.apply(raise));
            }
            report(doc.apply(Cmd::AddClip {
                track: video,
                source: info.path.clone(),
                at,
                source_in: Ticks::ZERO,
                source_out: info.duration,
            }));
            at += info.duration;
        }
    }

    report(doc.apply(Cmd::AddText {
        track: text,
        text: "TITLE CARD".to_owned(),
        at: Ticks::from_secs(1),
        duration: Ticks::from_secs(4),
        style: vedit_core::TextStyle::default(),
    }));

    // The grid goes in the status line. `TASK-0402` changes a number the user
    // cannot see anywhere else, and a change nobody can see is a change nobody
    // can check.
    let status = format!(
        "{} clip(s) from media/ · {} · grid {}",
        doc.clip_count(),
        label_of(doc.duration()),
        doc.timebase()
    );
    (doc, status)
}

/// Time the teardown of the window, field by field.
///
/// 🔴 **This is the measurement `TASK-0703` needs, and it cannot be a test.** The
/// hang happens on the user's machine, with their files and their driver. The
/// trace turns "it takes 4 or 5 seconds" into a step and a number.
///
/// The order is deliberate: the preview owns the decode workers, and the export
/// panel owns a SECOND GPU device. Each one is dropped on its own line, so the
/// gap between two lines names the one that waits.
impl Drop for Editor {
    fn drop(&mut self) {
        trace::mark("Editor::drop begins");
        // `take` moves the panel out and drops it here, alone, so its cost is its
        // own line instead of a share of the whole struct.
        drop(std::mem::take(&mut self.export));
        trace::mark("  export panel dropped (it can hold a second GPU device)");
        self.preview.close();
        trace::mark("Editor::drop ends");
    }
}

impl eframe::App for Editor {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 🔴 The first line of the shutdown. Everything after it is teardown, and
        // the user sees the window until the process ends.
        // 🔴 The first redraw is when the window becomes a window. Everything
        // before it is startup, and a person staring at a frozen frame cannot
        // tell startup from a hang.
        if self.redraws == 0 {
            trace::mark("first redraw — the window is live");
        }
        if !self.close_traced && ctx.input(|i| i.viewport().close_requested()) {
            self.close_traced = true;
            trace::mark("close requested — the user clicked the X");
        }
        let started = std::time::Instant::now();
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                // 🔑 The transport goes FIRST in the row, where a person looks
                // for it. `TASK-0701`.
                let playing = self.transport.is_playing();
                if ui
                    .button(if playing { "Pause" } else { "Play" })
                    .on_hover_text("space")
                    .clicked()
                {
                    self.toggle_play();
                }
                if ui.button("Stop").clicked() {
                    self.stop_playing();
                }
                ui.separator();
                ui.strong(format!("playhead {}", label_of(self.view.playhead())));
                ui.separator();
                ui.label(format!("duration {}", label_of(self.document.duration())));
                ui.separator();
                // 🔴 These two are diagnostics, and they are SHORT on purpose.
                // Measured with a capture on 2026-08-17: the full words plus the
                // transport pushed the row past 1280 pixels and printed on top
                // of "colour guessed". The ruler already shows the left edge, so
                // the long form paid for nothing.
                ui.label(format!("<{}", label_of(self.view.scroll())));
                ui.separator();
                ui.label(format!("{} t/px", self.view.ticks_per_pixel()));
                ui.separator();
                ui.label(format!("undo {}", self.history.depth()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // 🔴 The button lives in the RIGHT group, at the far edge.
                    // Measured on 2026-08-17 with a capture: drawn in the left
                    // group it pushed the row past 1280 pixels and printed on
                    // top of "colour guessed". Two labels in one place read as
                    // one broken label, and a capture is the only way to see it.
                    let label = if self.export.is_busy() {
                        "Export…"
                    } else {
                        "Export"
                    };
                    if ui.selectable_label(self.export.open, label).clicked() {
                        self.export.open = !self.export.open;
                    }
                    ui.separator();
                    // The matrix keys are printed under the preview, next to the
                    // picture they change. Once is enough.
                    ui.label(
                        "S cuts · ctrl+Z undo · wheel zooms · shift+wheel or middle drag pans",
                    );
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
                // 🔑 Paused and stopped look the same on a Play button, and they
                // are not the same: stop returns the playhead, pause does not.
                let (word, tint) = match self.transport.state() {
                    transport::State::Playing => {
                        ("playing", egui::Color32::from_rgb(120, 190, 130))
                    }
                    transport::State::Paused => ("paused", egui::Color32::from_rgb(240, 190, 90)),
                    transport::State::Stopped => ("stopped", egui::Color32::from_gray(140)),
                };
                ui.colored_label(tint, word);
                ui.separator();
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
                    // 🔴 `TASK-0702`. The lead is the number that says whether
                    // the playback holds, and it must stay above zero through a
                    // whole play. Zero while playing means the picture is being
                    // drawn from a frame that has not arrived, which the user
                    // sees as a stall and cannot tell from a broken edit.
                    let lead = self.preview.lead();
                    let tint = if !self.transport.is_playing() {
                        egui::Color32::from_gray(140)
                    } else if lead == 0 {
                        egui::Color32::from_rgb(235, 110, 100)
                    } else if lead <= vedit_media::PREFETCH_BELOW {
                        egui::Color32::from_rgb(240, 190, 90)
                    } else {
                        egui::Color32::from_rgb(120, 190, 130)
                    };
                    ui.colored_label(
                        tint,
                        format!("ahead {lead} frames ({} ms)", self.preview.lead_ms()),
                    );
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
        let (cut, undo, redo, toggle, rewind) = ctx.input(|i| {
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
                // Space is play and pause in every editor the user has met too.
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::Home),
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
        if self.play_on_start && !self.play_started && self.frames > 3 {
            self.play_started = true;
            self.toggle_play();
        }
        if toggle {
            self.toggle_play();
        }
        if rewind {
            self.transport.stop();
            self.view.set_playhead(Ticks::ZERO);
        }
        self.run_the_transport(ctx);
        self.preview.refresh(
            ctx,
            &self.document,
            self.view.playhead(),
            self.transport.is_playing(),
        );

        // The worker runs on its own thread, so nothing wakes the window on its
        // own. Ask for a redraw while a job is out, and the bar moves.
        if self.export.poll() || self.export.is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // `--export-now` presses the button once, on the first settled redraw.
        if self.export_now && !self.export_started && self.frames > 3 {
            self.export_started = true;
            self.export.start_now(&self.document);
            ctx.request_repaint();
        }
        if self.export.open {
            let (document, probed) = (&self.document, &self.probed);
            egui::SidePanel::right("export")
                .default_width(340.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .show(ui, |ui| self.export.draw(ui, document, probed));
                });
        }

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

#[cfg(test)]
mod tests {
    use super::*;

    /// 🔴 A command line flag that names a timeline position is a timeline
    /// position, so it obeys the rule: no `f64` ever reaches `Ticks`.
    #[test]
    fn a_position_reads_exactly_and_never_through_a_float() {
        assert_eq!(seconds_to_ticks("0"), Some(Ticks::ZERO));
        assert_eq!(seconds_to_ticks("47"), Some(Ticks::from_secs(47)));
        // 30.95 s at 90000 ticks. 0,95 x 90000 is 85500 exactly.
        assert_eq!(seconds_to_ticks("30.95"), Some(Ticks(30 * 90_000 + 85_500)));
        // The digit count must not change the answer.
        assert_eq!(seconds_to_ticks("1.5"), seconds_to_ticks("1.500000"));
        assert_eq!(seconds_to_ticks("1.5"), Some(Ticks(135_000)));
        // A fraction with no whole part, and a whole with a bare point.
        assert_eq!(seconds_to_ticks(".5"), Some(Ticks(45_000)));
        assert_eq!(seconds_to_ticks("2."), Some(Ticks::from_secs(2)));
    }

    /// A flag that cannot be read must be refused, never guessed at.
    #[test]
    fn a_position_that_is_not_a_position_is_refused() {
        for bad in ["", "  ", "-1", "-0.5", "abc", "1.2.3", "1.x", "one"] {
            assert_eq!(seconds_to_ticks(bad), None, "{bad:?} was accepted");
        }
    }
}
