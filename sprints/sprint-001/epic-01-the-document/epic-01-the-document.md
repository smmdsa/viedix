---
id: EP-01
title: The document
sprint: sprint-001
work: M
eye: NONE
---

# EP-01 — THE DOCUMENT

> **Every later feature is a `Cmd` variant. Build the bus before the features.**

## Goal

Make `core` hold a complete project: time, tracks, clips, transforms, the command
bus, undo, and the JSON file on disk. No GPU, no codec, no UI.

## Why this epic runs first

Two reasons, and the second one is the important one.

1. **`core` answers no open decision.** `D1` sends `media` and `render` to two
   different places. The EDL, the ticks, and the command bus survive both answers.
   This epic is the work that cannot become waste while the user decides.
2. **Every task here closes with `cargo test`.** The epic costs zero eye. It fills
   a sprint with progress that does not queue behind one person.

## Technical sheet

| item | value |
|---|---|
| crates touched | `core` only |
| dependencies | `serde`, `serde_json`, `thiserror`. Nothing else |
| forbidden here | `wgpu`, `ffmpeg`, `egui`, and any `f64` time value |
| time base | `Ticks(i64)`, 90000 per second |
| check | `cargo test -p core` and `cargo clippy -p core -- -D warnings` |

## The rule this epic installs

`Document::apply(Cmd) -> Result<Undo>` is the ONLY mutating method in the crate.
Every field of the document is private to it. A test asserts that the public API
of `core` exposes no other `&mut self` method.

📌 **This is cheap now and impossible later.** Once the UI writes a field directly,
undo, autosave, and the MCP tools each need their own copy of the logic.

## Tasks

| id | title | work | eye | owner |
|---|---|---|---|---|
| `TASK-0101` | Set up the cargo workspace with its five crates | S | NONE | agent |
| `TASK-0102` | Install ffmpeg and check the NVENC encoder | XS | NONE | user |
| `TASK-0103` | Write the `Ticks` type and its conversions | S | NONE | agent |
| `TASK-0104` | Write the EDL types for tracks, clips, and transforms | M | NONE | agent |
| `TASK-0105` | Write the `Cmd` enum and `Document::apply` with its inverse | M | NONE | agent |
| `TASK-0106` | Save and load the project as JSON | S | NONE | agent |

## Board

Run `node tools/sprint.mjs list --epic EP-01`.

## Verdicts

The user writes this section. The agent never writes here.

## Out of scope

- No decode and no render. `core` must not learn what a texture is.
- No text style beyond a plain struct. The shaper arrives in sprint 002.
- No keyframe evaluation. `SetKeyframe` stores the data; nothing reads it yet.
