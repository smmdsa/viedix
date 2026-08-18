---
id: TASK-0701
title: Play, pause and stop, with the playhead running
epic: EP-07
work: M
eye: RUN
owner: agent
refs:
  - crates/app/src/preview.rs
---

# TASK-0701 — Play, pause and stop, with the playhead running

## Why

The user asked for it on 2026-08-17: *"el editor no tiene botones de play stop
pause para poder previsualizar todo en el editor"*.

The window can show any frame and cannot show them in a row. Everything the
transport needs already exists: the cache decodes ahead on a worker, the playhead
is view state, and `D2` made the project grid the one the cache indexes on.

## What to do

1. Add play, pause and stop to the toolbar. Space plays and pauses. `Home` returns
   to the start.
2. Advance the playhead by the wall time between two redraws, converted to `Ticks`
   once. **No timeline position becomes an `f64`.**
3. Ask for a redraw while it plays, and stop asking when it pauses. A window that
   spins at 60 Hz while paused burns a laptop battery for nothing.
4. Stop at the end of the timeline. Play from the start when the playhead already
   sits at the end.
5. `stop` returns the playhead to where play started. `pause` leaves it.

## Done when

- **Artifact checked: the running window.** State that in the note.
- The user presses play, watches the edit, and writes a verdict on whether it plays.
- The playhead crosses a cut and the picture follows it.
- The clock does not drift: after 60 seconds of playback the playhead reads 60
  seconds, within one frame. **Wall time, not a count of redraws.**
- The worst work in one redraw stays under 33 ms while playing. The window already
  measures it and shows it.
- `cargo clippy --workspace --all-targets -- -D warnings` is green.

## Not covered

- **No sound.** The picture plays in silence. EP-07 says why, and it is not an
  oversight.
- **Frames can drop.** A source that decodes slower than it plays shows fewer
  frames. `TASK-0702` makes that rarer and does not make it impossible.
- No rate other than 1x, no reverse, no loop.
- No export of what is playing. The export path does not change here.
