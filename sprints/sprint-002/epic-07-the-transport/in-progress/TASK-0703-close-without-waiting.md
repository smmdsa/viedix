---
id: TASK-0703
title: Close the window without waiting for a decode
epic: EP-07
work: S
eye: RUN
owner: agent
refs:
  - crates/media/src/cache.rs
---

# TASK-0703 — Close the window without waiting for a decode

## Why

**The user clicks close and the window sits there for 4 to 5 seconds.** They found
it on 2026-08-18, right after the verdict on `TASK-0702`, and no test in this repo
was looking at the shutdown.

`FrameCache::drop` joins its decode worker. When that worker sits inside
`Command::output()`, the join waits for a whole `ffmpeg` process to finish. **There
is one cache per source**, and the drops run one after another, so the window pays
the sum.

**Measured on 2026-08-18 in WSL**, four sources of 320x180 to 1418x754, every one
of them with a decode out: `drop` took **407 ms**. The user runs full size frames
on Windows, where starting a process costs more, and reports 4 to 5 seconds.

🔴 **The join is not needed for safety.** The worker owns its `MediaInfo` and talks
only over channels. It touches no memory of the cache, so nothing it does after the
cache dies can reach freed data.

## What to do

1. Stop joining the worker in `FrameCache::drop`. Dropping the sender already ends
   its loop.
2. State in the source WHY it does not wait, so nobody puts the join back as a
   tidy-up.
3. Check that no `ffmpeg` process outlives the window by more than a moment. The
   child writes into a pipe whose reader dies with us, so it must fall over on its
   own.
4. Measure the shutdown before and after, and write both numbers down.

## Done when

- **Artifact checked: the window, closed by the user.** State that in the note.
- The user clicks close and writes a verdict on whether it closes at once.
- A test drops caches that all have a decode out, and the drop takes under 50 ms.
- No `ffmpeg` process is left running one second after the window closes.
- `cargo test --workspace` is green, and the playback of `TASK-0702` still holds.

## Not covered

- **No change to the decode path.** The run, the grid and the prefetch stay exactly
  as `TASK-0702` left them. That path carries a verdict and this task must not
  touch it.
- No cancellation of a decode in flight. Killing the child process is a bigger
  change to `decode_run`, and the window does not need it to close.
- No change to the export, which joins its own stderr thread on purpose and must
  keep doing so.
