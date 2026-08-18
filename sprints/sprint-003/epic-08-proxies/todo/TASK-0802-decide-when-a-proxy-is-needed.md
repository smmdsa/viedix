---
id: TASK-0802
title: Decide when a source needs a proxy from its measured decode cost
epic: EP-08
work: M
eye: NONE
owner: agent
blocked-by:
  - TASK-0801
---

# TASK-0802 — Decide when a source needs a proxy from its measured decode cost

## Why

`TASK-0801` builds a proxy for every source. **Most sources do not need one**, and
building them costs the user minutes of waiting and a second copy of the material
on disk. That is the exact cost the user refused for `D2` on 2026-08-17, when they
chose to normalise at READ time instead of at import.

**Measured on 2026-08-18**, one run of 12 frames, which covers 400 ms of video:

| source | size | cost of one run |
|---|---|---|
| `media/video-2.mp4` | 1418x754 | fast enough to build a lead |
| `media/video-4.mp4` | 1080x1920 | **341 ms**, so no lead is ever built |

🔑 **The rule is a ratio, not a resolution.** A source needs a proxy when one run
costs more than the video that run covers, with a margin. A resolution threshold
would be a guess about codecs, and this project measures instead.

## What to do

1. Time one real decode run per source at import, the way `Encoder::works` runs a
   real encode instead of reading a feature list.
2. Compare that cost against the wall time the run covers at the project grid.
   Name the margin and say why it is that number.
3. Build a proxy only for a source that fails the test.
4. Report the decision per source, with both numbers, where a person can read it.
5. Let the user force one on or off. A measurement taken once can be wrong.

## Done when

- A test feeds a fast cost and a slow cost and reads back the two decisions.
- A test proves the margin is applied, not just the raw comparison.
- The report names both numbers per source, so a wrong decision can be argued with.
- `cargo test --workspace` is green, and clippy reports nothing.

## Not covered

- **No timing on the UI thread.** The measurement runs where the decode runs.
- No prediction from the codec name or the resolution. This task measures.
- No re-measurement while the app runs. Once at import is enough.
