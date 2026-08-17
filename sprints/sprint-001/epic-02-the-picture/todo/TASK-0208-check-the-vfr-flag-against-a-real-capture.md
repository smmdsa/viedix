---
id: TASK-0208
title: Check the VFR flag against a real capture
epic: EP-02
work: XS
eye: NONE
owner: user
blocked-by:
  - TASK-0201
refs:
  - crates/media/src/probe.rs
  - docs/KNOWLEDGE.md
---

# TASK-0208 — Check the VFR flag against a real capture

## Why

`TASK-0201` built the probe and measured it against four files it makes itself, and
against one real file that already sat on the disk. That real file turned out to be
**CFR**, so the VFR flag has never been proved true against anything but a synthetic
file.

**Decision `D2` rests on this measurement.** `D2` asks whether the editor normalises
a variable rate to CFR at import, or stores the real timestamps. A synthetic file
built by dropping frames is regular in its own way. A phone or an OBS capture varies
because the encoder reacted to load, and that is the shape the editor will meet.

**The agent cannot do this task.** It cannot hold a phone and it cannot record a
screen on the Windows host.

## What to do

1. Record about 10 seconds. A phone video, or an OBS capture of anything moving.
   OBS is the better one: it varies the most under load.
2. Put the file in `E:\video-editor\media\`. Create the folder.
3. Run this from a WSL terminal in `/mnt/e/video-editor`:

   ```bash
   cargo run -p vedit-media --example probe -- media/<your-file>
   ```

4. Paste the output back. That output IS the deliverable.

## Done when

- The probe reports a real capture, and the report goes into `docs/KNOWLEDGE.md`
  with the name of the file.
- The `VFR` line and the three numbers under it are read against what
  `ffprobe -show_entries packet=pts` says for the same file.
- If the flag is wrong, the tolerance in `crates/media/src/probe.rs` is a number
  with a comment, and it moves.

## Not covered

- This does not answer `D2`. It gives `D2` the number it is missing.
- It does not test decode. `TASK-0202` owns that.
- One capture is one file. It is far better than zero, and it is not a survey.
