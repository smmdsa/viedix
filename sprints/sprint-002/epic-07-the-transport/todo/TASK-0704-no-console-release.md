---
id: TASK-0704
title: Stop the release build from opening a console
epic: EP-07
work: XS
eye: GLANCE
owner: agent
blocked-by:
  - TASK-0703
---

# TASK-0704 — Stop the release build from opening a console

## Why

**The release build opens a CMD window next to the editor, and the window is
black.** The user reported it on 2026-08-18, in the same message as the close
hang, and the two got confused with each other: a black console next to a window
that will not close reads as a crash.

`crates/app/src/main.rs` declares no `windows_subsystem`, so the linker builds a
console program. Windows then gives it a console, whether or not anything writes
to it.

⚠️ **It is not a defect while `TASK-0703` is open.** That console is the only live
view of the shutdown trace, and the user reads it to say where the hang is. This
task lands AFTER the hang is closed, which is why it is blocked by it.

🔴 **The trace must survive this change.** `crates/app/src/trace.rs` writes to a
file exactly so that a run with no console still leaves evidence. Hiding the
console must not become hiding the measurement.

## What to do

1. Add `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` to the
   top of `crates/app/src/main.rs`. The debug build keeps its console.
2. Check that the command line modes still work. `--probe`, `--export` and
   `--screenshot` write to stdout, and a program with no console has nowhere to
   write it. Name what happens to each.
3. If a command line mode needs the console, attach to the parent one instead of
   giving up the attribute. State which call does it and why.
4. Say in the source where the trace file lands, because it becomes the only
   output a release run leaves.

## Done when

- **Artifact checked: the release build, started by the user.** No console window
  appears next to the editor.
- The user looks at it and writes a verdict. Copy their words, never invent them.
- A release run still writes `vedit-trace.log` next to the executable.
- `--probe` and `--export` still report, or the task states exactly what changed
  for them and why that is right.
- `cargo test --workspace` is green, and clippy reports nothing.

## Not covered

- **No installer and no packaging.** An icon, a signature and a Start menu entry
  are a different job, and no task owns them yet.
- No logging framework. `trace.rs` writes lines, and a crate that adds levels and
  filters is not needed to close this.
- No change to the trace itself. `TASK-0703` owns what it measures.
