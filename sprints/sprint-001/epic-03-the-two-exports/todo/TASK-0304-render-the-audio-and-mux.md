---
id: TASK-0304
title: Render the audio and mux it with the video
epic: EP-03
work: M
eye: RUN
owner: agent
blocked-by:
  - TASK-0302
refs:
  - CLAUDE.md
---

# TASK-0304 — Render the audio and mux it with the video

## Why

`CLAUDE.md` puts audio on its own path and muxes at the end. That split is cheap to
build and it carries one risk: drift. A sync error of two frames is invisible in the
first second and obvious after two minutes.

**No test in this repo can hear it.**

## What to do

1. Decode the audio of each clip with `symphonia`. Resample with `rubato` to one
   project sample rate.
2. Render the audio timeline to a WAV file, cut at the same ticks as the video.
3. Mux the WAV and the video with `ffmpeg`. Do not re-encode the video.
4. Compare the audio duration against the video duration before the mux. Refuse a
   mismatch above one frame, and report both numbers.

## Done when

- **Artifact checked: an exported file with sound, watched end to end.** State that
  in the note.
- The user watches a clip with speech, at least two minutes long, and writes a
  verdict on the sync.
- The reported audio and video durations match within one frame.
- A cut in the middle cuts picture and sound at the same tick.

## Not covered

- No audio playback in the app. The user hears the exported file, not the preview.
- No mixing, no gain, and no fades.
- No waveform drawing on the timeline.
