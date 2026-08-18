---
id: TASK-0602
title: Add bezier easing with control points
epic: EP-06
work: S
eye: NONE
owner: agent
blocked-by:
  - TASK-0601
refs:
  - crates/core/src/edl.rs
---

# TASK-0602 — Add bezier easing with control points

## Why

The user asked for *"interpolación entre puntos por curva bezier o línea recta"*.
`Ease` today holds four curves with names: `Linear`, `In`, `Out` and `InOut`. **A
name is not a curve a person can shape.**

## What to do

1. Add a `Bezier` variant to `Ease` with two control points.
2. Solve it the way CSS does: the curve maps a fraction of the span to a fraction of
   the value, and the solver walks the x axis to find t.
3. Keep `Linear` as the default. A project that never asks for a curve reads the
   same as before.
4. Keep the four named curves. They stay as the shorthand for the common shapes.

## Done when

- `cargo test -p vedit-core` is green.
- A test with the control points of a straight line matches `Linear` inside one part
  in ten thousand.
- A test proves the curve is monotonic in time: no value travels backwards.
- A test loads a project saved before this task and reads `Linear` where the file
  says nothing.
- A test round trips a `Bezier` through JSON and back.

## Not covered

- **No curve in TIME.** The bezier shapes the value between two ticks. A curve that
  moved the ticks themselves would put a frame between two frames.
- No graph editor to drag the handles. The control points arrive in a `Cmd`.
- No spline through three or more keyframes. Each span carries its own curve.
