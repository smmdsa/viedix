---
id: TASK-0102
title: Install ffmpeg and check the NVENC encoder
epic: EP-01
work: XS
eye: NONE
owner: user
refs:
  - CLAUDE.md
---

# TASK-0102 — Install ffmpeg and check the NVENC encoder

## Why

The export path in `CLAUDE.md` pipes raw frames to `ffmpeg.exe`. The agent cannot
install a Windows binary or read the GPU of the host machine. Decision `D3` asks
whether the encoder is x264 or NVENC, and nobody can answer it without this output.

**This task blocks no other task today. It blocks the answer to `D3`.**

## What to do

1. Install `ffmpeg` on the Windows host. Put it on `PATH`.
2. Run `ffmpeg -version` and keep the output.
3. Run `ffmpeg -encoders | findstr nvenc` and keep the output.
4. Paste both outputs into `docs/KNOWLEDGE.md`, under a heading for the toolchain.

## Done when

- `ffmpeg -version` runs from a plain terminal, with no path prefix.
- `docs/KNOWLEDGE.md` holds the version string and the NVENC encoder list.

## Not covered

- This does not pick the encoder. That is decision `D3`, and it needs these numbers
  first.
- This does not install a GPU driver.
