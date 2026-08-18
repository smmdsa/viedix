---
id: TASK-0601
title: Evaluate keyframes and add the anchor
epic: EP-06
work: M
eye: NONE
owner: agent
refs:
  - crates/core/src/edl.rs
---

# TASK-0601 — Evaluate keyframes and add the anchor

## Why

`Clip::keyframes` returns a sorted list and the source comment says nothing reads
it. A document that stores a value nobody reads is a document that lies about what
the editor can do.

The anchor is the second half. `Transform.x` and `Transform.y` are the centre of
the clip, fixed. The user asked for a point of the clip that holds its position
while the rest moves, and that point cannot be expressed today.

## What to do

1. Add `Clip::transform_at(aspect, t)`. It starts from `transform_for(aspect)` and
   applies every property that carries keyframes at that tick.
2. Interpolate between the keyframe before and the keyframe after. Before the first
   keyframe hold the first value; after the last hold the last.
3. Honour the four `Ease` curves that already exist.
4. Add an anchor to `Transform`, in normalized clip space, 0.0 to 1.0, defaulting to
   the centre. Scale and rotation turn about it.
5. Add a `Cmd` variant that sets the anchor, with its inverse.

## Done when

- `cargo test -p vedit-core` is green.
- A test with two keyframes on `X` reads the midpoint at the middle tick.
- A test reads the first value before the first keyframe and the last value after
  the last.
- A test with no keyframes returns exactly `transform_for(aspect)`.
- A test scales a clip about an anchor in a corner and the corner does not move.
- **Every value stays exact in `Ticks`.** No timeline position becomes an `f64`.

## Not covered

- **Nothing moves on screen.** `TASK-0603` owns the renderer, and this task cannot
  be seen. That is why its eye is `NONE`.
- **No bezier yet.** `TASK-0602` adds the control points, and this task ships the
  four named curves that already exist.
- No keyframes on the crop of EP-05.
- No UI to place a keyframe.
