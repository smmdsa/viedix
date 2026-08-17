---
id: TASK-0203
title: Draw the timeline and the playhead in egui
epic: EP-02
work: M
eye: GLANCE
owner: agent
blocked-by:
  - TASK-0105
refs:
  - CLAUDE.md
---

# TASK-0203 — Draw the timeline and the playhead in egui

## Why

The timeline is a custom canvas. `egui` draws it directly, and that is the reason
`CLAUDE.md` picks an immediate mode toolkit: a retained widget tree buys nothing
here.

The task also proves the read path of the document. If the timeline reads `core`
cleanly, so will the renderer.

## What to do

1. Draw one lane per track, with a clip rectangle per clip.
2. Draw the playhead and a time ruler. Label the ruler in seconds, and compute every
   position from `Ticks`.
3. Let the user drag the playhead. Send no command; the playhead is view state, not
   document state.
4. Let the user zoom the time axis with the scroll wheel.

## Done when

- **Artifact checked: the app window.** State that in the closing note.
- The user drags the playhead across a two minute project and writes a verdict.
- The ruler labels stay correct at every zoom level. Check 1 second and 10 minutes.
- No pixel position in the timeline code comes from an `f64` time value.

## Not covered

- No preview picture. `TASK-0204` connects the playhead to a frame.
- No clip drag and no clip reorder. The sprint cuts one clip.
- No waveform. Audio drawing waits for `TASK-0304`.
