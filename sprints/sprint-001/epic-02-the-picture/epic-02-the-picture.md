---
id: EP-02
title: The picture
sprint: sprint-001
work: L
eye: RUN
---

# EP-02 — THE PICTURE

> **The first epic that costs the user's eye. Everything in it fails silently in a
> test and loudly on a screen.**

## Goal

Get one frame from a file onto the screen, draw the timeline, and let the user drag
the playhead and cut a clip.

## Why this epic runs second

It cannot start before `D1`. The decision picks the decode path, and the decode path
is the first task of the epic. EP-01 runs while the decision waits.

It must run before EP-03 for a harder reason: **the export path reuses this composite.**
If the picture is wrong on screen, the exported file carries the same error, and the
export adds its own on top. Two faults in one file take four times the work to split.

## Technical sheet

| item | value |
|---|---|
| crates touched | `media`, `render`, `app` |
| decode | `D1` picks it. Start with `ffmpeg-sidecar`, per `CLAUDE.md` |
| upload | RGBA8 to a `wgpu` texture. One texture per decoded frame |
| seek | decode from the previous GOP keyframe. Cache the result |
| scrub target | the user drags the playhead and the picture keeps up |

## What a test cannot tell you here

A test can assert that the decoder returned 1920 by 1080 pixels. It cannot tell you
that the picture is green, upside down, washed out, one frame late, or that the
scrub stutters. **Every task in this epic carries `GLANCE` or `RUN` for that reason,
and no green build closes one.**

## Tasks

| id | title | work | eye | owner |
|---|---|---|---|---|
| `TASK-0201` | Probe a media file and report duration, fps, and VFR | M | NONE | agent |
| `TASK-0202` | Decode one frame and draw it as a `wgpu` texture | L | GLANCE | agent |
| `TASK-0203` | Draw the timeline and the playhead in egui | M | GLANCE | agent |
| `TASK-0204` | Scrub the preview with a frame cache | L | RUN | agent |
| `TASK-0205` | Cut a clip at the playhead | S | RUN | agent |

## Board

Run `node tools/sprint.mjs list --epic EP-02`.

## Verdicts

The user speaks. The agent copies the words and never invents them.

### 2026-08-17 · `TASK-0210` · the phone clip, after the rotation fix

> "confirmo todo se ve bien ahora"

**Artifacts checked: `shots/task-0210-phone-preview.png`** (the window) **and
`shots/task-0210-phone-export.png`** (a still from the exported file). Both after
the probe started reporting the display size instead of the coded one.

🔴 **The user found this defect by LOOKING, and no test in this build could have.**
`media/video-4.mp4` carries a display matrix of -90 degrees: `ffprobe` reports
1920x1080 and `ffmpeg` decodes 1080x1920. **The two shapes hold the same 8294400
bytes**, so every length check passed and the picture read with the wrong stride.

⛔ **And the agent had reported "0 black frames" on that file without looking at a
frame.** The black counter measures that data arrived, not that the data is a
picture. It is the rule this project has written from the first day, and it was
broken by the agent, not by the code.

### 2026-08-16 · `TASK-0203` · the still picture only

> "el shots timeline.png lo veo y lo veo muy bien"

**What this verdict covers:** the render. The lanes, the clips, the ruler, the
labels, the fit of a 2:02 project, and the playhead at 0:47.

⛔ **What it does NOT cover:** the user had no `.exe` to run, so nobody dragged the
playhead and nobody turned the wheel. **A still picture cannot report that a zoom
feels anchored to the cursor.**

### 2026-08-17 · `TASK-0209` · the zoom and the pan

> "perfect, ahora si funciona excelente"

**Artifact checked: the live app under the user's hand.** The zoom moves at a pace
a person can follow, and the pan moves.

**This closes EP-02 except for `TASK-0208`, which only the user can start.**

### 2026-08-17 · `TASK-0205` · the cut, with two faults found next to it

> "funciona perfecto S undo/redo sin artefactos en los frames, el zoom funciona con
> el detalle que en el timeline se ejecuta de forma muy acelerada, hacer un pequeño
> scroll hace un zoom in/out muy pronunciado lo que genera que te pierdas , y en el
> timeline no estoy seguro si ya trabajamos o si toca esa task ahora el movimiento
> panning en el time line no existe"

**Artifact checked: the Windows build, under the user's hand.**

**`TASK-0205` closes on this.** The cut works, undo and redo work, and no frame
shows an artefact at a cut. That is the whole of what this task promised.

🔴 **Two faults reported next to it, and both are mine:**

1. **The zoom moves far too fast.** One small scroll swings the view so hard that
   the user loses their place.
2. **Panning does not exist.** The user asks whether it was ever built. It was
   not: `TASK-0203` asked for a zoom and never asked for a pan. **The toolbar
   said `shift+wheel pans` anyway.** A product that advertises a control it does
   not have is worse than one that stays silent, and no test catches that.

Both go to `TASK-0209`. They do not reopen this task, and they are not new scope:
the second one is a false claim already on screen.

### 2026-08-17 · `TASK-0204` · the scrub feels right, the number was wrong

> "en general se ve bien, el cabezal responde con buena fluides los controles 0, 6
> y 7 para el color funcionan, el peor redibujado esta por arriba de los 2000ms, en
> un segundo try el peor fue entorno a los 1700ms"

**Artifact checked: the Windows build, under the user's hand.** Two runs.

**The feel passes.** The playhead answers, and the colour keys work.

🔴 **The 2000 ms did not come from a stall. It came from a bad instrument.** The
window measured `unstable_dt`, the gap between two redraws, and `eframe` runs
reactively: it SLEEPS between events, and the sleep sat inside the gap. The egui
source says so where the field is declared. **The window was resting and the number
called it work.**

The metric now times the inside of `update` and nothing else. It reads 1.6 ms at
rest. One real stall was found and removed on the way: the colour bars were decoded
on the UI thread, which is one ffmpeg process, and the first one on a machine is a
cold start.

### 2026-08-17 · `TASK-0204` · the number, from the fixed instrument

> "perfecto ahora es muy bajo no supera los 10ms"

**The task closes on this.** Its `Done when` asked for the worst frame time during a
scrub, and here it is: **under 10 ms of work in one redraw, against the 16 ms a
redraw has at 60 Hz.** The UI thread is doing its own work and nobody else's.

📌 The first report on the same build said 2000 ms. Same window, same hand, same
scrub. **The only thing that changed was the instrument.**

### 2026-08-16 · `TASK-0202` · the colour matrix of an untagged file

> "709 es el correcto"

**Artifacts checked: `shots/colour-709.png` and `shots/colour-601.png`**, the same
frame of `media/video-2.mp4` through the two matrices, with the declared colour bars
next to it.

**The task closes on this, and it settles a real question.** The build assumes
BT.709 for a file that declares nothing. `ffmpeg` on its own would have picked
BT.601 for two of the three real files here, because it chooses by frame height and
they sit under 720 lines. **The default is now a measured choice, not a habit.**

⚠️ **This verdict is about colour and about nothing else.** It does not say the
preview is fast, and it cannot: the decode still runs on the UI thread. `TASK-0204`
carries that, and it needs its own verdict.

### 2026-08-16 · `TASK-0203` · the Windows build, running

> "exe funciona sin problema, continua"

**The task closes on this.** The user ran the Windows build and reported no fault.

⚠️ **This is a GENERAL verdict, and nobody interrogated it.** The user did not name
the drag, the wheel, or the anchor of the zoom, and the agent must not read those
into the words. If the zoom turns out to fight the cursor, this verdict did not miss
it: **it never asked.**

## Out of scope

- No export. EP-03 owns the file on disk.
- No audio playback. The picture comes first, and audio arrives with the mux.
- No proxies. A 4K source can scrub badly, and that is a known cost of this sprint.
