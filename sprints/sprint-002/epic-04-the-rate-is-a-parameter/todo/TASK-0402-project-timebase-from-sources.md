---
id: TASK-0402
title: Take the project timebase from the fastest source
epic: EP-04
work: S
eye: NONE
owner: agent
refs:
  - docs/KNOWLEDGE.md
---

# TASK-0402 — Take the project timebase from the fastest source

## Why

`Document::new` takes a timebase and every caller passes 30. A 60 fps source
imported into that project gets its cuts snapped to a 30 fps grid, and half its
frames become unreachable positions.

Decision `D2` names the rule: **the project timebase follows the fastest source,
rounded to a standard rate.**

## What to do

1. Add a `Cmd` variant that sets the timebase. The bus owns every mutation, so this
   one cannot be a setter.
2. When a source is added and its measured rate is higher than the current
   timebase, raise the timebase to it.
3. Round to the nearest standard rate: 24, 25, 30, 50, 60. Never to 90000.
4. Never lower it. Removing a fast clip must not move every other clip.

## Done when

- `cargo test -p vedit-core` is green, and a test adds a 60 fps source to a 30 fps
  project and reads back 60.
- A test adds a 30 fps source after the 60 fps one and the timebase stays at 60.
- A test feeds the measured rate of the phone capture, which declares 90000 fps,
  and the timebase reads 30.
- The undo of the variant restores the previous timebase.

## Not covered

- **This does not change the export rate.** `TASK-0401` owns that, and the two are
  different numbers on purpose.
- No resampling of existing clip positions. Raising the grid does not move a clip
  that already sits on a tick.
- No user setting for the timebase. It follows the sources. A manual override is a
  later task if the user asks for one.
