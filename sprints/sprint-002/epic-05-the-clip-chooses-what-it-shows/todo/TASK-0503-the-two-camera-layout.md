---
id: TASK-0503
title: Build the two camera vertical layout
epic: EP-05
work: M
eye: RUN
owner: agent
blocked-by:
  - TASK-0502
refs:
  - docs/BACKLOG.md
---

# TASK-0503 — Build the two camera vertical layout

## Why

This is the task the user asked for. Everything before it is the field and the
plumbing that make it possible.

**The shape, in the user's words on 2026-08-17:** one camera vertical, covering the
whole 9:16 frame. A second one, horizontal and smaller, on the face of the person
talking.

## What to do

1. Put the same source on two video tracks, over the same range of time, with two
   crops and two placements. **No new concept is needed: it is two clips.**
2. Give the second clip a per aspect override so the wide cut does not show the
   inset. The wide cut already holds the whole frame.
3. Add a way to build the pair from the app, so the user does not write two
   `Cmd`s by hand.
4. Show both clips in the pre-flight table, with their crops.

## Done when

- **Artifacts checked: the 9:16 file AND the 16:9 file, both watched end to end.**
  State that in the note.
- The user watches the tall file and writes a verdict on the framing: the main
  picture fills the frame, and the inset sits where the face is.
- **The wide file is unchanged by the second camera.** The user confirms it.
- The two clips read from one source. `ffprobe` shows one decode path and the
  export report shows two layers per frame.
- No frame is black.

## Not covered

- **No face detection and no tracking.** The inset sits where the user puts it, and
  it stays there. A face that walks away leaves the inset behind, and that is
  correct for this task.
- No preset library of layouts. One layout, built by hand.
- No border, no rounded corners, and no shadow on the inset.
- No animation of either camera. EP-06 owns movement, and the two do not depend on
  each other.
