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

## 🔴 The first diagnosis was wrong, and the trace is what corrected it

**Two causes were found. The first one was real and small. The second one was the
4 to 5 seconds, and it is not in this repo at all.**

| what | cost | how it was found |
|---|---|---|
| `FrameCache::drop` joined its decode worker | 446 ms | reasoned about, then measured |
| the `wgpu` instance asked for VULKAN on Windows | **~6 s** | the trace, plus a clock outside the process |

**Measured on 2026-08-18 with the Windows release build**, three runs each:

```text
VULKAN | DX12 | METAL   7,44 s · 8,52 s · 7,17 s   (whole process)
DX12 only               1,85 s · 1,49 s · 1,40 s
```

🔴 **The trace said the shutdown took 74 ms, and the user said 7 to 8 seconds.
Both were right.** Every mark this repo can write had already happened: the last
line, `main returns`, landed at 1531 ms while the process lived 7440 ms. **The gap
sat AFTER main returned**, where no instrumentation of ours can reach, so it took
a clock outside the process to see it.

The cause: the instance named `VULKAN | DX12 | METAL`, so on Windows it loaded the
Vulkan loader with every ICD and layer installed on the machine. Unloading them at
`DLL_PROCESS_DETACH` cost the six seconds. The backend list existed because WSLg
needs Vulkan, and it was never split per operating system.

⚠️ **`std::process::exit` does NOT fix it, and it was tried.** The delay is in the
C runtime unloading DLLs, which `exit` also performs. A blunt instrument that does
not work is worse than none, so it was removed.

⛔ **What was NOT the cause, and each was measured, not assumed:** the WSL to
Windows bridge (0,03 s for a program that does nothing), the probes (1,1 s for four
files), and the decode workers — the delay is the same with no media at all.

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
0. Name ONE backend per operating system: DX12 on Windows, Metal on macOS, Vulkan
   everywhere else. Write the two measurements next to it, because the next reader
   will want to add Vulkan back for WSL.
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
- The Windows release build exits in under 2 s, measured with a clock OUTSIDE the
  process. The trace cannot answer this one, and that is the lesson of this task.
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
