//! A trace of what the window does, and how long each step takes.
//!
//! # Why a file and not only the console
//!
//! 🔴 **The release build opens a console that shows nothing, and a hang looks
//! exactly like a black window.** The user reported both on 2026-08-18. A trace
//! that only reaches stdout is a trace nobody can send back.
//!
//! So every mark goes to a file next to the executable AND to stdout. The file
//! is the copy that survives a console nobody can read.
//!
//! # Every line is flushed
//!
//! 🔴 **A buffered trace of a hang is empty.** The line that says which step
//! never finished is the line still sitting in the buffer. Every [`mark`] flushes
//! before it returns, so the last line on disk is the step that did not come back.
//!
//! # The delta is the measurement, not the timestamp
//!
//! Each line carries the milliseconds since the process started AND the gap since
//! the previous mark. The gap is what names the slow step; the timestamp only
//! orders them.

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// The name of the file, next to the executable.
const FILE_NAME: &str = "vedit-trace.log";

struct Trace {
    started: Instant,
    last: Instant,
    file: Option<File>,
    path: PathBuf,
}

static TRACE: OnceLock<Mutex<Trace>> = OnceLock::new();

/// Where the trace goes: next to the executable, or the working directory.
///
/// The executable is where a person who double clicked the program will look.
/// A temp directory is correct and unfindable.
fn choose_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(FILE_NAME)))
        .unwrap_or_else(|| PathBuf::from(FILE_NAME))
}

/// Start the trace, and say on the console where it lives.
///
/// It truncates: one run, one file. A trace that grew across runs would make the
/// reader guess which shutdown they are looking at.
pub fn init() {
    let path = choose_path();
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&path)
        .ok();
    let now = Instant::now();
    let _ = TRACE.set(Mutex::new(Trace {
        started: now,
        last: now,
        file,
        path: path.clone(),
    }));
    println!("trace: {}", path.display());
    mark("start");
}

/// Write one step, with the gap since the step before it.
///
/// It never panics and never blocks on anything but its own lock. A trace that
/// could take the process down would be worse than no trace.
pub fn mark(step: &str) {
    let Some(cell) = TRACE.get() else { return };
    let Ok(mut trace) = cell.lock() else { return };
    let now = Instant::now();
    let total = now.duration_since(trace.started).as_millis();
    let gap = now.duration_since(trace.last).as_millis();
    trace.last = now;
    let line = format!("[{total:>7} ms] (+{gap:>6} ms) {step}");
    println!("{line}");
    let _ = std::io::stdout().flush();
    if let Some(file) = trace.file.as_mut() {
        let _ = writeln!(file, "{line}");
        // 🔴 Flush here, or a hang leaves the interesting line in the buffer.
        let _ = file.flush();
    }
}

/// Where the trace was written. The shutdown prints it again, so the last thing
/// on the console is the path to send back.
#[must_use]
pub fn path() -> PathBuf {
    TRACE
        .get()
        .and_then(|cell| cell.lock().ok().map(|t| t.path.clone()))
        .unwrap_or_else(choose_path)
}
