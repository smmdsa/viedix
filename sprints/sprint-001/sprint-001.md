---
id: sprint-001
title: Cut one clip and export it twice
status: active
started: 2026-08-16
epics:
  - EP-01
  - EP-02
  - EP-03
---

# SPRINT 001 — CUT ONE CLIP AND EXPORT IT TWICE

> **The sprint ends when one video file goes in, one cut happens, and two files
> come out: one 16:9 and one 9:16.**

## Scope

The thin vertical slice of the editor, end to end. Import, cut, preview, export.
No text, no keyframes, no transitions, no MCP server. Those wait for sprint 002.

## Objectives

| # | objective | how we check it |
|---|---|---|
| 1 | One media file imports and reports its real properties | `media.probe` prints duration, fps, and the VFR flag |
| 2 | Every mutation passes through `Cmd` | No mutating method exists outside `Document::apply` |
| 3 | Undo returns the document to the previous state | A property test applies and inverts 100 command sequences |
| 4 | The preview scrubs without a stall | The user drags the playhead and reports the feel |
| 5 | The same project exports to 16:9 and to 9:16 | The user watches both files |

## Why this scope

The three stages of the plan share one risk: the seam between the GPU composite
and the encoder. Text, keyframes, and MCP all sit on top of that seam. If the
export path is wrong, every feature above it is wrong in the same way, and the
error stays invisible until somebody watches a file.

**The slice buys the answer to that risk first, with the smallest feature set that
can produce a file.**

The two aspects belong in the FIRST sprint for the same reason. A canvas that
arrives late gets bolted onto clip coordinates that already exist in pixels.

## Open decisions

| id | question | what changes |
|---|---|---|
| `D1` | Own `wgpu` composite, or GStreamer Editing Services? | GES gives a working NLE engine and heavy Windows dependencies. Our own composite gives fine control and costs the decode path. Blocks EP-02 |
| `D2` | Normalize VFR to CFR at import, or store the real PTS? | CFR makes every later stage simple and resamples the source. Real PTS keeps the source honest and pushes the problem into seek and export |
| `D3` | Encode with `ffmpeg.exe` x264, or with NVENC? | The sidecar ships now. NVENC needs the in-process path, and the user has a 3070 Ti |

🔴 **The user answers these. The agent never picks one to unblock itself.**

## Definition of done

1. `cargo test --workspace` is green.
2. `cargo clippy --workspace --all-targets -- -D warnings` is green.
3. The user watched both exported files and wrote a verdict in an epic sheet.
4. `node tools/sprint.mjs check` is green.

## What this sprint does NOT do

- No text rendering. `cosmic-text` and `glyphon` wait for sprint 002.
- No keyframes and no transitions.
- No MCP server. The tools map onto `Cmd`, so they cost little AFTER `Cmd` exists.
- No proxies, and no optimized seek. Scrub can stall on a long file.
- No NVENC in process. See `D3`.

## Source

`CLAUDE.md`, sections "The command bus", "Canvas and aspect", and "Render and
export path".
