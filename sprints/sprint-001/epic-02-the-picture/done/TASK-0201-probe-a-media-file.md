---
id: TASK-0201
title: Probe a media file and report duration, fps, and VFR
epic: EP-02
work: M
eye: NONE
owner: agent
refs:
  - CLAUDE.md
---

# TASK-0201 — Probe a media file and report duration, fps, and VFR

## Why

Every later stage needs these numbers. Seek needs the keyframe layout. The timeline
needs the duration. The export needs the frame rate. And `CLAUDE.md` names VFR as a
trap: phone and OBS captures carry a variable frame rate, and a timeline that
assumes CFR drifts against them.

**The probe is also the cheapest place to answer `D2`.** A file that reports VFR
here forces the choice between normalizing and storing real PTS.

## What to do

1. Write `media::probe(path) -> MediaInfo`.
2. Return duration as `Ticks`, the frame rate as a rational, the resolution, the
   pixel format, the color matrix and range, and a `is_vfr` flag.
3. Detect VFR from the packet timestamps, not from the container header. A header
   often lies.
4. Return a typed error when `ffmpeg` is missing, and name the missing binary.

## Done when

- A probe of a CFR file returns correct values. Compare against `ffprobe` output by
  hand, once, and record the file in `docs/KNOWLEDGE.md`.
- The VFR flag is false for a CFR file, and true for a file whose frames are spaced
  irregularly.
- `cargo test -p media` covers the error when `ffmpeg` is absent.

📌 **One line of this section moved out on 2026-08-16, in the open.** It read: *"The
VFR flag is true for the OBS capture"*. No OBS capture exists on this machine, so
that check now lives in `TASK-0208`, which only the user can start. **The line was
moved, not dropped**, and `D2` waits on it.

## Not covered

- This does not decode a frame. `TASK-0202` does that.
- This does not fix VFR. It reports it. Decision `D2` picks the fix.
- This does not cache. A second probe of the same file runs again.
