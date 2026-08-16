---
id: TASK-0105
title: Write the Cmd enum and Document::apply with its inverse
epic: EP-01
work: M
eye: NONE
owner: agent
blocked-by:
  - TASK-0104
refs:
  - CLAUDE.md
---

# TASK-0105 — Write the `Cmd` enum and `Document::apply` with its inverse

## Why

This is the rule that the whole architecture rests on. The UI and the MCP server
both send a `Cmd`, and neither one touches the document. Undo, autosave, and the MCP
tool schema each come out of this one method for free.

**If the UI writes a field directly once, each of those three grows its own copy of
the logic, and the copies diverge.**

## What to do

1. Write the `Cmd` enum with `AddClip`, `TrimClip`, `SplitClip`, `AddText`, and
   `SetKeyframe`. Derive `Serialize` and `Deserialize`.
2. Write `Document::apply(&mut self, cmd: Cmd) -> Result<Undo, EditError>`. Return
   the inverse command.
3. Make `apply` the only `&mut self` method in the public API of the crate.
4. Write `UndoStack` with `push`, `undo`, and `redo`. It holds inverse commands only.
5. Reject an invalid command with a typed error. Never panic on user input.

## Done when

- A property test applies 100 random command sequences, undoes each one, and the
  document equals its start state.
- A test asserts that `apply` is the only public `&mut self` method. Check the API
  surface in the test, not in a comment.
- `AddText` and `SetKeyframe` store their data and change no rendering. That is
  correct for this sprint.

## Not covered

- No command log on disk. `TASK-0106` writes the document, not the log.
- No MCP server. The tools wrap this enum in sprint 002, and they add no logic.
- No keyframe evaluation. The renderer reads keyframes in a later sprint.
