---
id: TASK-0303
title: Export the same project to 16:9 and to 9:16
epic: EP-03
work: M
eye: RUN
owner: agent
blocked-by:
  - TASK-0302
refs:
  - CLAUDE.md
---

# TASK-0303 — Export the same project to 16:9 and to 9:16

## Why

This is the objective of the sprint and the reason the canvas is a parameter. The
user makes short vertical content and wide trailers from the same footage, and a
second edit for the second aspect defeats the tool.

## What to do

1. Add an export panel with two presets: `1920x1080` and `1080x1920`.
2. Export both from one project, with no edit between them.
3. Show the aspect and the fit of each clip before the export starts. A crop that
   surprises the user after a five minute encode is a bad trade.
4. Write the aspect into the output file name.

## Done when

- **Artifacts checked: BOTH exported files, watched end to end.** State that in the
  note.
- The user watches the 16:9 file on a monitor and the 9:16 file on a phone, and
  writes one verdict for each.
- The cut lands on the same frame in both files.
- Neither file needed an edit to the project between the two exports.

## Not covered

- No safe area guides and no auto-reframe. The user places the clip by hand.
- No per-platform bitrate presets.
- No batch export. Two runs, one preset each.
