---
id: TASK-0204
title: Scrub the preview with a frame cache
epic: EP-02
work: L
eye: RUN
owner: agent
blocked-by:
  - TASK-0202
  - TASK-0203
refs:
  - CLAUDE.md
---

# TASK-0204 — Scrub the preview with a frame cache

## Why

This task decides whether the editor is usable. `CLAUDE.md` names the reason: you
cannot jump to any frame, you decode from the previous GOP keyframe. Without a cache
the scrub is unplayable, and no test in this repo can tell you that.

**Only the user's hand on the playhead closes this task.**

## What to do

1. Decode on a worker thread. Never block the UI thread on a decode.
2. Cache decoded frames by source and position. Evict the oldest first, and cap the
   cache by bytes, not by frame count.
3. On a seek, decode forward from the previous keyframe and keep the frames you pass.
   The user often scrubs back over them.
4. Draw the last good frame while the next one decodes. Never draw black.

## Done when

- **Artifact checked: the live app under the user's hand.** State that in the note.
- The user scrubs a 1080p clip back and forth and writes a verdict on the feel.
- The cache reports its size in the UI, and it holds under its cap during a one
  minute scrub.
- The UI thread never stalls. Measure the frame time during a scrub and record the
  worst value in `docs/KNOWLEDGE.md`.

## Not covered

- No proxies. A 4K source can still scrub badly, and the sprint accepts that.
- No audio scrub.
- No playback at speed. Scrub is a drag, not a play button.
