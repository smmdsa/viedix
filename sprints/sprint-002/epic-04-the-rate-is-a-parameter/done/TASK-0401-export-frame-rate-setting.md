---
id: TASK-0401
title: Make the export frame rate a setting
epic: EP-04
work: S
eye: RUN
owner: agent
refs:
  - docs/KNOWLEDGE.md
---

# TASK-0401 — Make the export frame rate a setting

## Why

The user said it on 2026-08-17: *"para export a youtube por ejemplo puede ser 60fps
el ideal, de hecho lo esperado es que se pueda decir en la config de export a
cuantos fps exportar"*.

The field already exists. `ExportSettings.fps` is a parameter today, and every
caller fills it with `document.timebase()`. **This task stops that one line from
being the only answer.**

## What to do

1. Add `--fps <n>` to the command line. It sets `ExportSettings.fps` and nothing
   else.
2. Add the same setting to the export panel, next to the aspect checkboxes.
3. Offer the rates that the tick base carries exactly: 24, 25, 30, 50, 60. Let the
   user type another one.
4. Show the frame count for the chosen rate before the export starts. The panel
   already prints it for the project rate.

## Done when

- **Artifact checked: a 60 fps exported file, played end to end.** State that in
  the note.
- The same project writes a 30 fps file and a 60 fps file with no edit between
  them, and the user plays both and writes a verdict on the motion.
- `ffprobe` reports `r_frame_rate=60/1` on the second file, and twice the frames of
  the first.
- The cut lands on the same second in both files.

## Not covered

- **No frame interpolation.** A 60 fps export from a 30 fps source repeats each
  frame. The motion does not get smoother, and the file is not wrong.
- No per aspect rate. One export, one rate, both canvases.
- No bitrate setting. `TASK-0303` left that out and this task does not add it.
- **This does not touch the project timebase.** `TASK-0402` owns that.
