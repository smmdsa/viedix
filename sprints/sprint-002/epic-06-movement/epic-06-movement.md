---
id: EP-06
title: Movement
sprint: sprint-002
work: L
eye: RUN
---

# EP-06 — MOVEMENT

> **The keyframes are already in the document. Nothing reads them.**

## Goal

A clip travels between keyframes, on a straight line or on a bezier curve, around
an anchor the user picks.

## Why this epic exists, in the user's words

On 2026-08-17: *"una suerte de tool de animación de path que me permita en el
timeline colocar keyframes y se haga la interpolación entre puntos por curva bezier
o línea recta asociado a un punto dado del clip que se mantiene en posición ya sea
centrado o como se configure y mueva todo el clip"*.

## 🔴 What already exists, and what is missing

**Measured with `grep` on 2026-08-17.**

| exists | where |
|---|---|
| `Keyframe { prop, at, value, ease }` | `crates/core/src/edl.rs` |
| `SetKeyframe` and `ClearKeyframe` | `crates/core/src/cmd.rs` |
| `Prop`: `X`, `Y`, `Scale`, `Rotation`, `Opacity` | `crates/core/src/edl.rs` |
| the project saves and loads them | `crates/core/src/project.rs` |

| missing | detail |
|---|---|
| the interpolation | **not one line exists.** The keyframes are stored and nobody reads them |
| the renderer reading them | `layers_at` calls `transform_for(aspect)`, which is static. It needs `transform_at(aspect, t)` |
| a real bezier | `Ease` is four named curves. A path needs control points |
| the anchor | `Transform.x/y` **are the centre of the clip, and that is fixed** |

🔑 **The comment in the source says it plainly today: "Kept sorted by property,
then by tick. Nothing reads it yet."** This epic is what makes that comment false.

## Technical sheet

| item | value |
|---|---|
| crates touched | `core`, `render`, `app` |
| new in `core` | an evaluator, an anchor field, a bezier variant of `Ease` |
| new in `render` | `layers_at` resolves the transform AT a tick |
| time | every position is `Ticks`. **No `f64` reaches a timeline position** |
| the curve | the bezier runs in the value, not in the tick. A curve that moved time would break the frame grid |

## Why the anchor is not a detail

A clip that turns or scales around its centre cannot pin a corner. The user asked
for *"un punto dado del clip que se mantiene en posición"*. **That point is the
anchor, and today it does not exist as a field.**

## Tasks

| id | title | work | eye | owner |
|---|---|---|---|---|
| `TASK-0601` | Evaluate keyframes and add the anchor | M | NONE | agent |
| `TASK-0602` | Add bezier easing with control points | S | NONE | agent |
| `TASK-0603` | Animate a clip in the timeline and in the export | L | RUN | agent |

## Board

Run `node tools/sprint.mjs list --epic EP-06`.

## Verdicts

The user speaks. The agent copies the words and never invents them.

*None yet.*

## Out of scope

- **No keyframes on the crop.** EP-05 adds the crop and this epic does not animate
  it. A moving crop is a second pass over both.
- No motion blur.
- No graph editor. The user places keyframes on the timeline, not on a curve sheet.
- No easing presets by name beyond what `Ease` already holds.
