---
id: TASK-0201
title: Probe a media file and report duration, fps, and VFR
epic: EP-02
work: M
eye: NONE
owner: agent
needs-decision: D1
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

- A probe of a CFR file and a probe of an OBS capture both return correct values.
  Compare against `ffprobe` output by hand, once, and record the two files in
  `docs/KNOWLEDGE.md`.
- The VFR flag is true for the OBS capture and false for the CFR file.
- `cargo test -p media` covers the error when `ffmpeg` is absent.

## Not covered

- This does not decode a frame. `TASK-0202` does that.
- This does not fix VFR. It reports it. Decision `D2` picks the fix.
- This does not cache. A second probe of the same file runs again.
