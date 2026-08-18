---
id: TASK-0603
title: Animate a clip in the timeline and in the export
epic: EP-06
work: L
eye: RUN
owner: agent
blocked-by:
  - TASK-0602
refs:
  - crates/render/src/layout.rs
---

# TASK-0603 — Animate a clip in the timeline and in the export

## Why

The evaluator and the curve are arithmetic that a machine can prove. **Movement is
not.** A path that reads correct in a test can still stutter, drift, or land a
frame late, and only a person watching the file can say so.

## What to do

1. Make `layers_at` call `transform_at(aspect, t)` instead of
   `transform_for(aspect)`. It already receives the tick.
2. Draw the keyframes on the timeline, on the clip that owns them.
3. Let the user place a keyframe at the playhead, and remove one, through `Cmd`.
4. Draw the path across the preview, so the user sees the line the clip travels.
5. Show which curve a span carries.

## Done when

- **Artifact checked: an exported file with a clip that moves, watched end to
  end.** State that in the note.
- The user watches a clip travel between two keyframes and writes a verdict on the
  motion. A straight span and a curved span both get a verdict.
- **The preview and the export agree.** The user compares one still from each at
  the same tick and the clip sits in the same place.
- The move lands on the same tick in the 16:9 file and in the 9:16 file.
- The scrub stays usable while a clip animates. The worst work in one redraw stays
  under 33 ms, which the window already measures.

## Not covered

- **No keyframes on the crop.** EP-05 owns the crop and this task does not animate
  it.
- No motion blur.
- No graph editor. The handles of a bezier are not draggable yet.
- No copy and paste of a keyframe set between clips.
