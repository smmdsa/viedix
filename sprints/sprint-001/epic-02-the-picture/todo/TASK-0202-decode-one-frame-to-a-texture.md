---
id: TASK-0202
title: Decode one frame and draw it as a wgpu texture
epic: EP-02
work: L
eye: GLANCE
owner: agent
blocked-by:
  - TASK-0201
refs:
  - CLAUDE.md
---

# TASK-0202 — Decode one frame and draw it as a `wgpu` texture

## Why

This is the first pixel on screen, and it is the task where the color trap lands.
`CLAUDE.md` names it: BT.709 against BT.601, full range against limited. A wrong
choice here looks like a slightly flat picture, and every later frame inherits it.

## What to do

1. Decode the frame at a given `Ticks` position to RGBA8.
2. Convert with the matrix and the range that `TASK-0201` reported. Do not assume
   BT.709 for every file.
3. Upload the frame to a `wgpu` texture and draw it in the app window.
4. Draw a reference file with known values next to it. A color bar file works.

## Done when

- **Artifact checked: the preview frame.** State that in the closing note.
- The user looks at the color bar frame and the source frame side by side, and
  writes a verdict.
- A test asserts that a BT.601 limited-range source and a BT.709 full-range source
  take different conversion paths.

## Not covered

- **This says nothing about the exported file.** The export path re-reads these
  pixels and re-tags them. `TASK-0302` owns that check.
- No seek and no cache. One frame, one decode.
- No audio.
