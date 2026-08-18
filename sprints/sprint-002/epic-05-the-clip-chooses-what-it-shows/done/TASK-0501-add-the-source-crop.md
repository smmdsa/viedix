---
id: TASK-0501
title: Add the source crop to the EDL and to Cmd
epic: EP-05
work: M
eye: NONE
owner: agent
refs:
  - CLAUDE.md
---

# TASK-0501 — Add the source crop to the EDL and to Cmd

## Why

The document can say where a clip goes and how big it is drawn. **It cannot say
which part of the source it shows.** That one missing field is the whole reason the
two camera layout is impossible today.

`vedit-core` is the crate with no GPU and no codec. Adding the field here is cheap
today and expensive once the UI, the MCP server and the renderer all read it.

## What to do

1. Add a crop rectangle to `Clip`, in normalized source space, 0.0 to 1.0. Default
   to the whole frame.
2. Give it a per aspect override, keyed by `Aspect`, exactly like `Transform`.
   A wide cut and a tall cut frame the same source differently.
3. Add one `Cmd` variant that sets it, and return its inverse from `apply`.
4. Keep it out of the JSON when it is the default, the same way `per_aspect` does.
5. Reject a rectangle with no area, and a rectangle that leaves the source.

## Done when

- `cargo test -p vedit-core` is green.
- A property test applies and inverts the new variant and reads the document back
  unchanged.
- A test saves a project with a crop, loads it, and compares it field by field.
- A test reads a clip with no crop and gets the whole frame.
- `crates/core/tests/dependencies.rs` still passes: no new dependency, and no pixel
  reaches `core`.

## Not covered

- **Nothing is drawn.** `TASK-0502` owns the composite, and this task cannot be
  seen. That is why its eye is `NONE`.
- No UI to set it. `TASK-0503` places the two cameras.
- No rotation and no mask.
- No crop on a text clip. A text clip has no source to cut.
