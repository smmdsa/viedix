---
id: TASK-0206
title: Capture the window to a PNG from the command line
epic: EP-02
work: S
eye: NONE
owner: agent
refs:
  - crates/app/src/main.rs
---

# TASK-0206 — Capture the window to a PNG from the command line

## Why

This task was not planned. It appeared inside `TASK-0203`, and it is written down
because work that appears and stays unwritten is work that gets lost.

**The measured bottleneck of this project is the user's eye.** Eight of the fifteen
tasks in sprint 001 need a human to look at something. Every one of those costs the
same person the same attention, and the agent had no way to tell a broken window
from a good one before spending it.

A capture flag fixes that. The agent renders the real window, looks at the PNG,
fixes what is obviously wrong, and only then asks. It is also the same shape as
`preview.frame_at` over MCP, which sprint 002 needs.

## What to do

1. Add `--screenshot <path>` to the app. Render the real window, write one PNG,
   and close.
2. Add `--playhead <seconds>`, so a capture can show a real state and not only the
   start of the timeline.
3. Wait three frames before the capture. The first frames lay out fonts and panels.
4. Report the path and the size on success, and the reason on failure.

## Done when

- `cargo run -p vedit-app -- --screenshot shots/timeline.png --playhead 47` writes
  a 1280x720 PNG and exits.
- The PNG shows the same window the user sees. It is a render, not a drawing.
- The capture found real faults on its first run. **It did:** the opening zoom
  showed 11 seconds of a 2:02 project, and a clip name ran outside its rectangle.
  Both are fixed in the same commit.

## Not covered

- **This does not replace a verdict.** The agent looking at its own PNG is not the
  user's eye, and `sprints/sprints.md` still holds that rule.
- A PNG says nothing about the feel of a scrub. `TASK-0204` owns that, and it stays
  `eye: RUN`.
- No video capture, and no capture of a running session from outside.
