---
id: EP-03
title: The two exports
sprint: sprint-001
work: L
eye: RUN
---

# EP-03 — THE TWO EXPORTS

> **The sprint closes here. One project, two files, two aspects.**

## Goal

Composite the timeline into a named canvas, pipe the frames to `ffmpeg.exe`, mux the
audio, and produce a 16:9 file and a 9:16 file from the same project.

## Why this epic runs third

It needs the composite from EP-02. It also holds the risk that the whole sprint
exists to buy: **the seam between the preview and the file.**

## Technical sheet

| item | value |
|---|---|
| crates touched | `render`, `media`, `app` |
| path | composite → readback → stdin of `ffmpeg.exe` as `-f rawvideo` |
| pixel format | `rgba` in, `yuv420p` out. Tag BT.709 explicitly |
| presets | `1920x1080` for 16:9 · `1080x1920` for 9:16 |
| audio | rendered on its own path. `ffmpeg` muxes at the end |
| encoder | `D3` picks x264 or NVENC |

## 🔴 The rule of the three artifacts

`sprints.md` holds it in full. In this epic it means one thing: **a `Done when` that
names only the preview closes nothing.** Each task states which of the three
artifacts it checked, by name.

The four faults that live at this seam:

1. Color range and matrix. A file that plays washed out passed every test.
2. Aspect fit. A clip that fills 16:9 crops in 9:16.
3. Frame timing. A dropped frame is fine in a preview and wrong in a file.
4. Audio drift. It appears only near the end of a long export.

## The canvas rule

The renderer signature is `(Document, Aspect, size)`. **The document holds no canvas
size.** If a task adds a pixel size to a clip, the second export becomes a second
code path, and the sprint fails its own objective.

## Tasks

| id | title | work | eye | owner |
|---|---|---|---|---|
| `TASK-0301` | Composite the timeline into a named canvas | M | GLANCE | agent |
| `TASK-0302` | Pipe the frames to ffmpeg.exe as rawvideo | M | GLANCE | agent |
| `TASK-0303` | Export the same project to 16:9 and to 9:16 | M | RUN | agent |
| `TASK-0304` | Render the audio and mux it with the video | M | RUN | agent |

## Board

Run `node tools/sprint.mjs list --epic EP-03`.

## Verdicts

The user speaks. The agent copies the words and never invents them.

### 2026-08-17 · `TASK-0301` · the same frame on both canvases

> "listo shots se ven bien"

**Artifacts checked: `shots/canvas-16x9.png` and `shots/canvas-9x16.png`**, one
frame of `media/video-2.mp4` composited to 1920x1080 and to 1080x1920 from the
same document, with no edit in between.

**The task closes on this.** The vertical canvas fills edge to edge with no bars
and no shear, which is what the row padding would have broken.

⚠️ **This verdict is about the composite and nothing else.** No file has been
written yet. `TASK-0302` owns the encoder, and the export is a different artifact
from a canvas.

## Out of scope

- No NVENC in process. `D3` can pick NVENC through the CLI; the in-process encoder
  waits for a later sprint.
- No render queue and no background export. The app can block during an export.
- No format matrix. One codec, one container, two sizes.
