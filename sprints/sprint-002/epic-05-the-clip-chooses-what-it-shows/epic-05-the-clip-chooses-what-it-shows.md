---
id: EP-05
title: The clip chooses what it shows
sprint: sprint-002
work: L
eye: RUN
---

# EP-05 — THE CLIP CHOOSES WHAT IT SHOWS

> **One source, on screen twice, at two framings. That is the vertical cut the
> user actually makes.**

## Goal

A clip shows a rectangle OF its source instead of the whole frame. With that field,
the two camera vertical layout stops being a feature and becomes two clips.

## Why this epic exists, in the user's words

On 2026-08-17: *"para el export vertical es muy común que hoy se usen 2 cámaras
que enfocan la salida, una que suele ser vertical para cubrir todo el vertical
video y otra horizontal pero más chica, esta horizontal suele colocarse en el
rostro del presentador"*.

## 🔴 Why it cannot be done today

`Transform` moves, scales and turns **the whole source frame**. `FitMode::Cover`
crops, but it crops whatever the aspect arithmetic leaves over — not a region a
person chose.

**Measured on 2026-08-17 with the pre-flight table of the export panel:**

| source | fit | 16:9 | 9:16 |
|---|---|---|---|
| `video-2.mp4` (1418x754) | `Cover` | crops 5% | **crops 70%** |
| `video.mp4` | `Cover` | crops 38% | **crops 49%** |

The vertical cut throws away most of the frame, and **nothing in the document says
WHICH part it keeps.**

## Technical sheet

| item | value |
|---|---|
| crates touched | `core`, `render`, `app` |
| new field | a crop rectangle on the clip, in normalized source space, 0.0 to 1.0 |
| per aspect | the crop takes an override per `Aspect`, the same way `Transform` does |
| new `Cmd` | one variant that sets the crop. The bus owns every mutation |
| render | the crop becomes the `uv` range of the quad. No new pass |

🔑 **The crop is normalized, like everything else in the document.** A crop in
pixels would break the moment the same project met a source of another size, and it
would put a pixel back in `core`, which the workspace rule forbids.

## The order inside the epic

`TASK-0501` touches `core` only, so it is `NONE` and any machine can prove it.
`TASK-0502` draws it, so it is `GLANCE`. `TASK-0503` builds the real layout, so it
is `RUN`. **The eye cost climbs on purpose: the cheap proof runs first.**

## 🔴 The rule of the three artifacts

The tall file is the artifact of this epic. A crop that reads right on a preview
frame and wrong in the 9:16 file has failed, and only the file says so.

## Tasks

| id | title | work | eye | owner |
|---|---|---|---|---|
| `TASK-0501` | Add the source crop to the EDL and to Cmd | M | NONE | agent |
| `TASK-0502` | Draw the crop in the composite | M | GLANCE | agent |
| `TASK-0503` | Build the two camera vertical layout | M | RUN | agent |

## Board

Run `node tools/sprint.mjs list --epic EP-05`.

## Verdicts

The user speaks. The agent copies the words and never invents them.

### 2026-08-19 · `TASK-0502` · the crop draws

> "los crops estan bien"

**Artifacts checked: four composited frames**, `shots/canvas-16x9.png` and
`shots/canvas-9x16.png` against `shots/crop-16x9.png` and `shots/crop-9x16.png`,
all four drawn on the user's RTX 3070 Ti with the Windows toolchain.

**What a machine measured before the verdict.** The tall canvas, from the same
1418x754 source:

| | drawn onto a 1080x1920 canvas |
|---|---|
| no crop, `Cover` | **3611x1920** — 70% of the width falls off the edges |
| crop 50% x 100% | **1080x1920** — exact, and the column was chosen |

Seven GPU tests pass on the real card. Two are new and the four colour fixture is
what makes them able to fail: a crop of the top left quarter reads back as ONE
colour at nine points of both canvases, and a square region of a wide source is
drawn square with bars at the sides. `the_row_padding_does_not_shear_the_tall_canvas`
still passes, which this task was required not to break.

⛔ **The verdict covers a composited FRAME, not an exported file.** The rule of the
three artifacts in `sprints/sprints.md` counts them apart, and the tall file is the
artifact of this epic. `TASK-0503` is the task that produces it.

⛔ **It also does not cover a layout.** One clip with a crop is not two cameras.

## Out of scope

- **No face detection.** The user places the second camera by hand. This epic is
  what makes an automatic version possible; it is not that version.
- No rotation inside the crop. The rectangle stays parallel to the frame.
- No mask and no rounded corners on the inset.
- No border and no drop shadow around the second camera.
