---
id: TASK-0705
title: Stop the cache asking forever past the end of a file
epic: EP-07
work: S
eye: RUN
owner: agent
---

# TASK-0705 — Stop the cache asking forever past the end of a file

## Why

**The window drags with a lag, and the user described it exactly: "como si hubiera
algún proceso loop corriendo".** They were right, and it is not a feeling.

`FrameCache` has no idea that a file can end. When the playhead sits past the last
picture of a source, `frame_at` misses, asks the worker, gets an EMPTY run back,
clears `in_flight`, and the next redraw asks again. `crates/app/src/preview.rs`
requests a repaint 16 ms later on every miss, so the window turns that into
**about 60 ffmpeg processes a second, for as long as the playhead stays there**.

**Measured on 2026-08-18** with `a_position_past_the_end_settles_instead_of_asking_forever`:
20 asks for one position past the end started **20 decodes**. One per ask, with no
upper bound.

🔴 **The playhead lands there on its own, every single time.** Playback stops at
`document.duration()`, which is the end of the container. Decision `D5` measured
`media/video-4.mp4`: the container runs 10,033 s and the picture runs 9,919 s,
**3 black frames**. So the app enters this loop at the end of every full play and
never leaves it.

🔑 **The export already solves this.** `SourceReader` in `crates/render/src/export.rs`
carries `ended_at` and answers `None` from memory once a position came back empty.
The cache never got the same field.

⚠️ This is not decision `D5`. `D5` asks whether a clip SHOULD last as long as its
container. This task is about a cache that asks the same dead question forever, and
it is a defect at any answer to `D5`.

## What to do

1. Add `ended_at` to `FrameCache`. An empty run records the position that was asked
   for.
2. Refuse to request a position at or past `ended_at`. Answer `None` from memory,
   the way a hit is answered from memory.
3. Clear it in `set_colour`, next to the frames. A new colour re-reads the file.
4. Expose `past_the_end`, so `crates/app/src/preview.rs` can tell "the frame is on
   its way" from "there is no frame there and there never will be".
5. Stop the 16 ms repaint in `preview.rs` for the second case. A window that asks
   to be woken for an answer that cannot come never goes idle.

## Done when

- **Artifact checked: the running window.** The user plays to the end of the
  timeline, leaves the playhead there, and drags the window.
- The user looks at it and writes a verdict. Copy their words, never invent them.
- `a_position_past_the_end_settles_instead_of_asking_forever` goes green, and it
  goes RED without this task.
- No `ffmpeg` process starts while the playhead rests past the end of a source.
- The playback of `TASK-0702` still holds. This must not cost the lead.
- `cargo test --workspace` is green, and clippy reports nothing.

## Not covered

- **No answer to `D5`.** Whether the clip should stop at its picture instead of its
  container is the user's call and stays open.
- No hold of the last frame. Drawing the last picture instead of black is one of
  the three ways out of `D5`, and it belongs to whoever answers it.
- No change to the export. `SourceReader` already carries this and needs nothing.
