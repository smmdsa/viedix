---
id: TASK-0302
title: Pipe the frames to ffmpeg.exe as rawvideo
epic: EP-03
work: M
eye: GLANCE
owner: agent
blocked-by:
  - TASK-0301
refs:
  - CLAUDE.md
---

# TASK-0302 — Pipe the frames to ffmpeg.exe as rawvideo

## Why

`CLAUDE.md` picks the sidecar over an embedded ffmpeg on purpose: compiling ffmpeg
on Windows costs days, and the CLI path works today. This task crosses the seam that
the whole sprint exists to test.

**The first file out of this task is the first artifact that a preview cannot check.**

## What to do

1. Read the composited texture back to CPU memory. Align the row stride; `wgpu` pads
   rows to 256 bytes and a naive copy shears the picture.
2. Start `ffmpeg.exe` with `-f rawvideo -pix_fmt rgba` on stdin, and write frames.
3. Tag the output color space explicitly. Do not let the encoder guess.
4. Report the encoder stderr to the user when it exits non-zero. Name the exit code.

## Done when

- **Artifact checked: an exported 16:9 file, opened in a player.** State that in the
  note.
- A 10 second export plays with no shear, no tearing, and no color shift against the
  preview frame at the same tick. The user compares one still from each and writes a
  verdict.
- The frame count of the file equals the frame count the timeline says.
- A missing `ffmpeg.exe` produces an error that names the binary and the fix.

## Not covered

- **This does not check the 9:16 file.** `TASK-0303` owns that artifact.
- No audio. The file is silent, and that is correct at this step.
- No NVENC. Decision `D3` picks the encoder, and this task uses whatever it picks.
- No progress bar. The app can block.
