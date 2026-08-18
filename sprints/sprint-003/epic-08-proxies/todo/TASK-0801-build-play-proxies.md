---
id: TASK-0801
title: Build a proxy file per source and play it in the preview
epic: EP-08
work: L
eye: RUN
owner: agent
---

# TASK-0801 — Build a proxy file per source and play it in the preview

## Why

**A 1080x1920 phone capture cannot be played from its own file.** Measured on
2026-08-18: one run of 12 frames costs 341 ms and covers 400 ms of video, so the
decode never builds a lead. `TASK-0706` made it stutter instead of freezing, which
is the contract, and the user still sees a picture that jerks.

⛔ **Scaling inside the decode does not fix it, and it was measured**: the same run
at 540x960 costs 312 ms against 341. The cost is decoding H.264 at 1080x1920. The
smaller picture has to already exist on disk.

## What to do

1. Encode a proxy per source with the `ffmpeg` CLI, the path `D1` chose. Pick a
   height that keeps the aspect and lands near the preview panel size.
2. Put it in a folder that `.gitignore` already covers, keyed by the source path
   and its size and modification time. A source that changed gets a new proxy.
3. Build it OFF the UI thread and report progress. A first import must not freeze
   the window, which is the same rule `preview.rs` already holds.
4. Read the proxy in `FrameCache` when one exists, and the original when it does
   not. The cache keeps decoding to the project grid either way.
5. 🔴 **Leave the export reading the ORIGINAL file.** State it in the source.
6. Measure one run of the proxy against one run of the source, and write both
   numbers down.

## Done when

- **Artifact checked: the running window.** The user plays the phone clip.
- The user looks at it and writes a verdict. Copy their words, never invent them.
- One run of the proxy costs under a third of one run of the source, measured.
- A test proves the export path reads the original file and never the proxy.
- A second start does not rebuild a proxy that is already there.
- `cargo test --workspace` is green, and clippy reports nothing.

## Not covered

- **No choice about WHICH sources get one.** This task builds a proxy for every
  source. `TASK-0802` adds the measurement that decides.
- No hardware decode, and no resolution ladder.
- No proxy for audio. The sound already renders from the original.
