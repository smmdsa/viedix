---
id: TASK-0205
title: Cut a clip at the playhead
epic: EP-02
work: S
eye: RUN
owner: agent
blocked-by:
  - TASK-0204
refs:
  - CLAUDE.md
---

# TASK-0205 — Cut a clip at the playhead

## Why

The cut is the one edit the sprint promises. It is also the first time the UI sends
a command, so it proves the bus end to end: a key press becomes a `Cmd`, the document
changes, the timeline redraws, and undo puts it back.

## What to do

1. Bind a key to a cut at the playhead.
2. Send `Cmd::SplitClip`. Add no logic in the UI. The split rule lives in `core`.
3. Bind undo and redo to the standard keys, over `UndoStack`.
4. After a cut, keep the playhead where it was. A jumping playhead breaks the flow.

## Done when

- **Artifact checked: the live app under the user's hand.** State that in the note.
- The user cuts a clip, undoes, redoes, and writes a verdict.
- The frame at the cut point is the same frame before and after the cut. Check it
  with one preview frame on each side.
- `grep` finds no document field write in `app`. Every change goes through `apply`.

## Not covered

- No ripple delete and no roll. One cut, and the two parts stay in place.
- No snapping. The cut lands on the exact playhead tick.
