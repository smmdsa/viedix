---
id: TASK-0502
title: Draw the crop in the composite
epic: EP-05
work: M
eye: GLANCE
owner: agent
blocked-by:
  - TASK-0501
refs:
  - crates/render/src/compositor.rs
---

# TASK-0502 — Draw the crop in the composite

## Why

The field means nothing until the GPU reads it. The composite already builds a quad
per layer with a `uv` range of 0.0 to 1.0. **The crop IS that range.** No new pass,
no new shader, one changed function.

## What to do

1. Carry the crop into `LayerSpec` and into `Layer`.
2. Turn it into the `uv` corners of the quad in `quad()`.
3. Feed the cropped size, not the source size, into `place()`. A 400x400 region of
   a 1920x1080 source is a square, and `Cover` must treat it as one.
4. Show the crop in the pre-flight table of the export panel, next to the fit.

## Done when

- **Artifact checked: one preview frame per aspect, with a crop that is not the
  whole frame.** State that in the note.
- A GPU test crops the top left quarter of a four colour frame and reads back a
  canvas that is entirely the top left colour.
- A GPU test crops a square region of a wide source and the placement fills a
  square, with no stretch.
- The tall canvas test still passes. The row padding trap does not change here, and
  a crop must not reintroduce it.
- `cargo clippy --workspace --all-targets -- -D warnings` is green.

## Not covered

- **This does not build the layout.** One clip with a crop is not two cameras.
  `TASK-0503` owns that, and it is the task the user watches.
- No UI to drag the crop rectangle. The values come from a `Cmd`.
- No animation of the crop over time. That would be a keyframe on a crop, and EP-06
  does not cover it either.
