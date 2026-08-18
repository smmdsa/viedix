---
id: EP-04
title: The rate is a parameter
sprint: sprint-002
work: S
eye: RUN
---

# EP-04 — THE RATE IS A PARAMETER

> **Decision `D2` says the rate is a parameter. Half of it landed. This is the
> other half.**

## Goal

The export writes at a rate the user picks. The project timebase comes from the
fastest source instead of a constant.

## Why this epic runs first

It is the smallest epic in the sprint and nothing blocks it, so it clears the way
for the two that carry real risk. It also closes a decision.

**Measured on 2026-08-17, the half that landed:** `decode_run` asks ffmpeg for a
constant grid, and the export of a variable rate phone capture fell from 121,7 s to
14,6 s, with the black frames going from 5 to 3 — and the 3 that remain are the
audio tail, not the rate.

**The half that did not land:** `ExportSettings.fps` is a field that every caller
fills with `document.timebase()`, and `Document::new` takes 30 and never changes.
So a project cannot write a 60 fps file, and a 60 fps source is edited on a 30 fps
grid.

## Technical sheet

| item | value |
|---|---|
| crates touched | `core`, `render`, `app` |
| already exists | `ExportSettings.fps`, `MediaInfo::measured_frame_rate`, `decode_run(.., grid)` |
| missing | the setting in the panel and on the command line, and the project rate |
| exact rates | 90000 divides by 24, 25, 30, 50, 60 and 120 with no remainder |
| the 1001 family | 23.976, 29.97 and 59.94 round to under half a tick. Measured on 2026-08-16 |

## The two rates are not one rate

| rate | what it decides | who sets it |
|---|---|---|
| project timebase | where a cut lands when it snaps, the grid the user edits on | the fastest source |
| export rate | what the file carries | the user, per export |

🔴 **A build that keeps them equal cannot edit at 30 and publish at 60.** The user
asked for exactly that on 2026-08-17.

## Tasks

| id | title | work | eye | owner |
|---|---|---|---|---|
| `TASK-0401` | Make the export frame rate a setting | S | RUN | agent |
| `TASK-0402` | Take the project timebase from the fastest source | S | NONE | agent |

## Board

Run `node tools/sprint.mjs list --epic EP-04`.

## Verdicts

The user speaks. The agent copies the words and never invents them.

### 2026-08-17 · `TASK-0401` · the rate as a setting

> "perfecto todo funciona tal como es esperado, y aproveche para probar hacer un
> export y tambien funciona todo perfecto"

**Artifacts checked: an exported file, played by the user**, from a build whose
export panel and command line both carry the rate.

⚠️ **This is a GENERAL verdict and it was not interrogated.** The user was asked
whether they had played the 60 fps file and answered that the export works. They
did not name the rate, so **the verdict covers the export path and not the motion
of a 60 fps file made from 30 fps sources.**

**What a machine did close, and what it did not:**

| checked by a machine | value |
|---|---|
| frames, 30 against 60 | 360 and 720 |
| `r_frame_rate` | `30/1` and `60/1` |
| duration | 12,000000 s on both |
| the cut, same instant in both | 42,9 dB and 49,3 dB across rates, against 13,6 dB across the cut |

⛔ **Still open, and not a defect:** a 60 fps export from a 30 fps source repeats
frames. The motion does not get smoother. `TASK-0401` states it and no test can
judge it.

## Out of scope

- **No frame interpolation.** A 60 fps file from a 30 fps source repeats frames.
  Inventing the frames between them is a different feature and a much larger one.
- **No per source rate override.** The project has one grid.
- **No rate change in the middle of a project.**
