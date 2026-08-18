---
id: TASK-0210
title: Read the rotation matrix, so a phone clip is not sheared
epic: EP-02
work: S
eye: GLANCE
owner: agent
refs:
  - docs/KNOWLEDGE.md
---

# TASK-0210 — Read the rotation matrix, so a phone clip is not sheared

## Why

The user looked at the window on 2026-08-17 and the phone clip was diagonal
streaks of colour. **No test in this build could have caught it.**

| what | value |
|---|---|
| what `ffprobe` reports | `width=1920 height=1080` |
| what `ffmpeg` decodes | **1080x1920** |
| why | the file carries a display matrix with `rotation=-90` |
| bytes of each shape | 8294400 and 8294400 |

🔴 **The two shapes weigh the same**, so `DecodeError::WrongSize` never fired,
`ComposeError::BrokenFrame` never fired, and the export reported zero black
frames. The picture was read with the wrong stride and every number stayed green.

## What to do

1. Read `side_data_list` in the probe and take the `rotation` of the display
   matrix.
2. Report the DISPLAY size in `MediaInfo`: a quarter turn swaps width and height.
3. Keep the rotation in `MediaInfo`, to be reported and never applied. **The
   decoder already applies it.**
4. Print it in `--probe`, so a size that disagrees with other tools explains
   itself.

## Done when

- **Artifact checked: one preview frame of the phone clip, and one still from the
  exported file.** State that in the note.
- The user looks at the phone clip in the window and writes a verdict.
- `--probe` reports 1080x1920 for `media/video-4.mp4` and names the turn.
- A test proves a quarter turn swaps the shape, and that the two shapes hold the
  same number of bytes. **That second assertion is the whole trap.**
- The three files with no rotation report the size they always did.

## Not covered

- **No rotation applied by us.** ffmpeg auto-rotates on decode, and applying it a
  second time would turn the picture back.
- No user control to turn a clip. That is a transform, and it is a different
  feature.
- No rotation of a clip that has none.
