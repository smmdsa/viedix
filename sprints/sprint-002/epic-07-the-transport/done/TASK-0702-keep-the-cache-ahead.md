---
id: TASK-0702
title: Keep the cache ahead of the playhead
epic: EP-07
work: M
eye: RUN
owner: agent
blocked-by:
  - TASK-0701
refs:
  - crates/media/src/cache.rs
---

# TASK-0702 — Keep the cache ahead of the playhead

## Why

`TASK-0701` plays whatever the cache already holds. **The cache was built for a
scrub**, which jumps and then waits. Playback is the opposite: it walks forward at
a known speed, and it says exactly which frame it needs next.

A cache that does not use that knowledge shows a picture that stutters, and the
user cannot tell a slow decode from a broken edit.

## What to do

1. When the transport plays, ask the worker for the run AFTER the playhead, not the
   run under it.
2. Ask early enough. One run is `RUN_LENGTH` frames, and the fixed cost of a decode
   is the process: about 45 ms, plus 5 ms a frame, measured on 2026-08-16.
3. Do not throw away a frame the playhead has not reached yet. The eviction is
   oldest first today, and oldest is not the same as least useful when playing.
4. Show how far ahead the cache runs, next to the numbers the status bar already
   holds.
5. Warm the NEXT clip before the playhead crosses a cut.

## Done when

- **Artifact checked: the running window, on the whole timeline.** State that in
  the note.
- The user plays the whole project and writes a verdict on whether the picture
  holds.
- The picture does not stall when the playhead crosses a cut into another source.
- The status bar reports how many frames sit ahead of the playhead, and the number
  stays above zero through a whole play.
- Memory stays under the cap. The cache already holds itself to it and this task
  must not raise it.

## Not covered

- **No proxies.** A 4K source may still decode slower than it plays. Proxies are
  named in `docs/BACKLOG.md` and belong to a later sprint.
- No optimized seek. Decoding still starts from the previous keyframe.
- No sound, still. See EP-07.
- No change to the export path. The export never drops a frame and never reads
  this cache.
