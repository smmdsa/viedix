---
id: EP-08
title: Proxies
sprint: sprint-003
work: M
eye: RUN
---

# EP-08 — PROXIES

> **A source that decodes slower than it plays gets a smaller file made ahead of
> time, and the preview reads that instead.**

## Goal

Every source plays smoothly in the window, whatever it is. The export keeps reading
the original file, always.

## Why this epic exists, with the numbers that forced it

**Measured on 2026-08-18 against `media/video-4.mp4`, a 1080x1920 phone capture:**

| what | cost |
|---|---|
| one run of 12 frames | **341 ms** |
| what those 12 frames cover | **400 ms** of video |
| the same run scaled to 540x960 inside ffmpeg | **312 ms** |

🔴 **Scaling at decode time buys 29 ms of 341, and that is the whole point of this
epic.** The cost is decoding H.264 at 1080x1920. It is not the scaling, and it is
not the pixel transfer. **A proxy has to be a SEPARATE FILE, encoded ahead of
time**, or it is not a proxy at all.

`TASK-0706` made that file stutter instead of freezing, which is the contract in
`sprints/sprints.md`. It did not make it smooth, and it said so.

## Technical sheet

| item | value |
|---|---|
| crates touched | `media`, `app` |
| already exists | `decode_run` with a grid, `FrameCache`, `frame_near` |
| missing | the proxy file, the choice to build one, and where it lives |
| the encoder | `ffmpeg` CLI, the same path `D1` chose |

## The rule that must not break

🔴 **The EXPORT never reads a proxy.** A proxy is a smaller picture, and an export
that shipped one would ship a defect no test in this repo can see. The preview
reads the proxy; `crates/render/src/export.rs` reads the original file.

## Tasks

| id | title | work | eye | owner |
|---|---|---|---|---|
| `TASK-0801` | Build a proxy file per source and play it in the preview | L | RUN | agent |
| `TASK-0802` | Decide when a source needs a proxy from its measured decode cost | M | NONE | agent |

## Board

Run `node tools/sprint.mjs list --epic EP-08`.

## Verdicts

The user speaks. The agent copies the words and never invents them.

## Out of scope

- **No proxy for the export.** See the rule above.
- No hardware decode. That is a different lever and a larger one.
- No proxy of a proxy, and no resolution ladder. One smaller file per source.
