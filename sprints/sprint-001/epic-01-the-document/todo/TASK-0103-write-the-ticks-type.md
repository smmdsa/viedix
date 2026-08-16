---
id: TASK-0103
title: Write the Ticks type and its conversions
epic: EP-01
work: S
eye: NONE
owner: agent
blocked-by:
  - TASK-0101
refs:
  - CLAUDE.md
---

# TASK-0103 — Write the `Ticks` type and its conversions

## Why

`CLAUDE.md` states the rule: time is `Ticks(i64)` in base 90000, and never `f64`.
Float drift on a timeline is invisible for an hour and then costs days. The rule
holds only if the type makes the wrong thing hard to write.

## What to do

1. Write `Ticks(i64)` in `core`. Give it `Add`, `Sub`, `Ord`, and `serde`.
2. Write `Ticks::from_seconds_rational(num, den)` and `Ticks::from_frame(n, fps)`,
   where `fps` is a rational, not a float.
3. Write `to_frame(fps) -> i64` and `to_seconds_f64()`. Name the second one
   `to_seconds_f64` so every call site shows that it leaves the exact world.
4. Do NOT write `From<f64> for Ticks`. A caller that needs it must round on purpose.

## Done when

- `cargo test -p core` covers: 29.97 fps round trips over 100000 frames with zero
  drift, and a negative tick sorts before zero.
- `grep -r "f64" core/src` returns only `to_seconds_f64` and its test.

## Not covered

- No VFR handling. Decision `D2` owns that, and it stores PTS values that are
  already `Ticks`.
- No timecode string parsing.
