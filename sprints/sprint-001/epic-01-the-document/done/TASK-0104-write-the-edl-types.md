---
id: TASK-0104
title: Write the EDL types for tracks, clips, and transforms
epic: EP-01
work: M
eye: NONE
owner: agent
blocked-by:
  - TASK-0103
refs:
  - CLAUDE.md
---

# TASK-0104 — Write the EDL types for tracks, clips, and transforms

## Why

The document is the product. Every later crate reads it, and the MCP server returns
it whole. `CLAUDE.md` fixes two properties that are cheap now and expensive later:
the transform lives in normalized canvas space, and the document holds no canvas
size.

## What to do

1. Write `Document`, `Track`, `Clip`, `Transform`, `FitMode`, and `Aspect` in `core`.
2. Store every transform value in the range 0.0 to 1.0. Add a doc comment that says
   why, with one line about the 9:16 export.
3. Give `Clip` an optional per-aspect transform override, keyed by `Aspect`.
4. Give every id type a distinct newtype. `TrackId` must not accept a `ClipId`.
5. Keep the fields private. Expose readers only.

## Done when

- `cargo test -p core` covers: a clip serializes and deserializes without loss, and
  an aspect override falls back to the base transform when it is absent.
- No type in `core` holds a pixel width or a pixel height.
- A `ClipId` fails to compile in a `TrackId` position. Check it by hand once.

## Not covered

- No effects and no filters. The sprint cuts and exports; it does not process.
- No keyframe curve evaluation. `TASK-0105` stores keyframes and nothing reads them.
- No media metadata inside the document. The probe result belongs to `media`.
