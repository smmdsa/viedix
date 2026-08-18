---
id: EP-07
title: The transport
sprint: sprint-002
work: L
eye: RUN
---

# EP-07 — THE TRANSPORT

> **Play, pause, stop. The editor can be watched instead of exported.**

## Goal

The playhead runs on its own, at the project rate, and the preview follows it. The
user watches the edit in the window.

## Why this epic pays for itself faster than any other

**Every `RUN` verdict in this project costs an export today.** The agent writes a
file, the user opens it in a player, watches, and comes back. Sprint 001 spent four
verdicts that way.

With a transport, most of those verdicts happen in the window, in the second after
the change. **The measured bottleneck of this project is the user's eye**, and this
epic is the one that makes an hour of it go further.

🔑 **It also lowers the cost of `TASK-0603`.** Judging a movement by exporting a
file and opening it is the slowest way to judge a movement.

## Why it was not in sprint 001

Sprint 001 promised a cut and two files. A transport is not on that path: **a file
exports the same whether or not a person can play the timeline.** The user asked
for it on 2026-08-17, after watching the first exports.

## Technical sheet

| item | value |
|---|---|
| crates touched | `app` |
| the clock | wall time, converted to `Ticks` once per redraw |
| the frames | `FrameCache`, which already decodes a RUN ahead and never blocks |
| the rate | the project timebase. `D2` made that the grid the cache indexes on |
| the keys | space plays and pauses. `Home` returns to the start |

🔴 **The UI thread still never decodes.** `crates/app/src/preview.rs` states that
rule and measured the cost behind it: one frame is about 105 ms and a redraw has
16. Playback makes the rule harder to keep, not softer.

## The honest limit of this epic

**Playback shows the frames the cache already holds.** A source that decodes slower
than it plays will drop frames on screen. That is correct for a preview and wrong
for an export, and `sprints.md` already names the difference:

> Frame timing. The preview drops frames and stays usable. The export must not.

## Tasks

| id | title | work | eye | owner |
|---|---|---|---|---|
| `TASK-0701` | Play, pause and stop, with the playhead running | M | RUN | agent |
| `TASK-0702` | Keep the cache ahead of the playhead | M | RUN | agent |
| `TASK-0703` | Close the window without waiting for a decode | S | RUN | agent |
| `TASK-0704` | Stop the release build from opening a console | XS | GLANCE | agent |
| `TASK-0705` | Stop the cache asking forever past the end of a file | S | RUN | agent |
| `TASK-0706` | Show the nearest frame so a slow source stutters instead of freezing | S | RUN | agent |

## Board

Run `node tools/sprint.mjs list --epic EP-07`.

## Verdicts

The user speaks. The agent copies the words and never invents them.

### 2026-08-17 · `TASK-0701` · play, pause and stop

> "perfecto todo funciona tal como es esperado"

**Artifact checked: the running window.** The user pressed play, watched the
timeline run, and reported it behaves as expected.

**What the capture measured before the verdict:** the playhead reached 0:01 under
its own clock, the state read `playing`, and the worst work in one redraw was
**3,4 ms** with four sources in the cache. The limit that makes a preview stutter
is 33 ms.

⛔ **The verdict does not cover a long play.** `TASK-0702` owns whether the cache
stays ahead of the playhead across a whole timeline, and dropped frames are named
as expected behaviour until it lands.

### 2026-08-18 · `TASK-0702` · the cache ahead of the playhead

> "el editor funciona bien play fluido con cortes en los clips perfecto"

**Artifact checked: the running window, played across the whole timeline.** The
user names the cut crossing on purpose, which is the case the task was written
for: the next clip reads another file, so its cache is cold and its worker has
not started a process.

**This closes the caveat `TASK-0701` left open.** Dropped frames were declared
expected behaviour until this task landed. The user reports the play is smooth
and the cuts hold, so they are no longer expected.

**What a machine measured before the verdict:** the lead read 5 frames at a cold
start and 12 once the run filled, memory stayed at 146 MB of a 192 MB cap, and
`eviction_throws_out_what_is_behind_and_keeps_what_is_ahead` goes red against the
old rule with the right message.

⛔ **The verdict does not cover a 4K source.** No proxy exists, and a file that
decodes slower than it plays still drops frames. `docs/BACKLOG.md` holds proxies.

🔴 **The same session found a defect this verdict does NOT cover:** the window
takes 4 to 5 seconds to close. `TASK-0703` owns it. The user found it by closing
the app, and no test in this repo was looking.

### 2026-08-18 · `TASK-0703` · the window closes at once

> "close cierra instantaneo muy bien"

**Artifact checked: the release build on Windows, closed by the user.**

**What a machine measured before the verdict**, three runs of each, whole process:

```text
VULKAN | DX12 | METAL   7,44 s · 8,52 s · 7,17 s
DX12 only               1,85 s · 1,49 s · 1,40 s
```

🔴 **The first diagnosis was wrong and the trace corrected it.** The decode worker
join was real and cost 446 ms. The other six seconds were the Vulkan loader
unloading on Windows, AFTER `main` returned, where no trace of ours reaches.

### 2026-08-18 · `TASK-0705` · the ffmpeg loop is gone

> "no lag al mover"

**Artifact checked: the running window, dragged by the user.**

**What a machine measured before the verdict:** 20 asks for one position past the
end of a file started 20 decodes, and now start 1.

⛔ **The verdict covers the drag, not a 4K source.** No proxy exists.

### 2026-08-18 · `EP-03` export, next to these

> "el export se ve tambien bien sin problemas sin lag sin cuelgues el export esta
> excelente"

**Artifact checked: the exported files, played by the user.** Not a task of this
epic, and recorded here because it was said in the same breath as the three above.

🔴 **The same message found a defect none of these cover:** the phone capture plays
a couple of frames in the PREVIEW and then the picture stops, while stepping frame
by frame is clean. `TASK-0706` owns it.

### 2026-08-18 · `TASK-0706` · the picture keeps moving

> "esta mejor igualmente no son la prioridad los rec desde el telefono, ahora va un
> poco mejor"

**Artifact checked: the running window, playing the phone capture.**

⚠️ **This verdict is "better", not "good", and the task promised exactly that.**
Walking 300 frames of that file, the picture went from 16 shown to 291. It stutters
and it no longer dies, which is the contract in `sprints/sprints.md`.

**The user set the priority themselves and it is not this file.** Smooth playback of
a 1080x1920 phone capture needs a proxy, measured at 341 ms per run against 400 ms
of video, and a decode-time downscale buys 29 ms of that. It went to `sprint-003`,
`EP-08`, on their call: *"podemos dejarlo como tarea para siguiente sprint la de
generar proxies"*.

## Out of scope

- **No sound during playback.** The user hears the exported file. In process audio
  needs `symphonia`, which `TASK-0304` ruled out on purpose and which belongs to
  the task that brings it in.
- No playback rate other than 1x. No shuttle, no reverse.
- No loop and no in and out points.
- No frame accurate stepping with the arrow keys. That is a scrub, and the scrub
  already exists.
