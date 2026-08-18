---
id: sprint-002
title: One source, two cameras, and movement
status: active
started: 2026-08-17
epics:
  - EP-04
  - EP-05
  - EP-06
  - EP-07
---

# SPRINT 002 — ONE SOURCE, TWO CAMERAS, AND MOVEMENT

> **The sprint ends when one source appears twice in the vertical cut — a full
> frame behind, a smaller framing on the face — and a clip moves along a path the
> user drew.**

## Scope

The two things the user asked for on 2026-08-17, and the two halves of `D2` that
sprint 001 decided and did not finish.

No text, no transitions, and no MCP server. Those wait for sprint 003, and the
reason is in "What this sprint does NOT do".

## Why this sprint runs beside sprint 001

Sprint 001 met its objective on 2026-08-17: one project, two files, both watched,
with sound. **Two tasks stay open in it and both belong to the user.** The board
computes across every sprint, so `next` hands out work from here while those two
wait. Nothing blocks.

🔴 **Sprint 001 does not close because this one opened.** It closes when the user
finishes `TASK-0102` and `TASK-0208`.

## Objectives

| # | objective | how we check it |
|---|---|---|
| 1 | The export rate is a setting, not the project timebase | The user plays a 60 fps file made from the same project as a 30 fps one |
| 2 | A clip shows a REGION of its source, not the whole frame | A frame shows the face, cropped from a wide source |
| 3 | One source fills the vertical cut twice, at two framings | The user watches the 9:16 file |
| 4 | A clip moves between keyframes, on a line or on a curve | The user watches the move in the export |
| 5 | Every new mutation is a `Cmd` variant | No mutating method exists outside `Document::apply` |
| 6 | The edit can be watched in the window, not only exported | The user presses play and watches the timeline run |

## Why this scope, in this order

**EP-04 finishes a decision that is already made.** `D2` says the render grid
drives the decode and the export rate is a parameter. The decode half landed on
2026-08-17 and cut a VFR export from 121,7 s to 14,6 s. The rate half did not. **A
half applied decision reads as a whole one and rots quietly.**

**EP-05 comes before EP-06 because a crop is a field and an animation is a
machine.** Both change how a clip resolves to a `Placement`, and doing the simple
one first means the harder one lands on a path that already moved once.

**EP-07 arrived on 2026-08-17, after the user asked for play, pause and stop.** It
is the epic with the best return: **every `RUN` verdict costs an export today**, and
a transport moves most of them into the window. It lowers the cost of `TASK-0603`
in particular, because judging a movement by exporting a file is the slowest way to
judge a movement.

**EP-05 and EP-06 come before the MCP server, and that is the load bearing reason
for the order.** `CLAUDE.md` maps one MCP tool onto one `Cmd` variant. Every variant that
arrives after the server costs a second pass over the server. The crop adds a
variant. The keyframe work changes one.

## Open decisions

*None blocks this sprint.* `D5` sits in `docs/BACKLOG.md` and asks whether a clip
lasts as long as its container or as long as its picture. Today it lasts the
container, which keeps the audio tail and costs a black flash of 0,114 s at the end
of a phone clip. **It blocks no task here.**

## Definition of done

1. `cargo test --workspace` is green.
2. `cargo clippy --workspace --all-targets -- -D warnings` is green.
3. The user watched the vertical file with two cameras and wrote a verdict.
4. The user watched a clip move and wrote a verdict.
5. The user played the timeline in the window and wrote a verdict.
6. `node tools/sprint.mjs check` is green.

## What this sprint does NOT do

- **No text rendering.** `cosmic-text` and `glyphon` wait for sprint 003. Text is
  independent of everything here, so it costs nothing to move it.
- **No transitions.** A transition mixes two clips over time. Movement comes first,
  because a transition is a keyframe with two sources.
- **No MCP server.** It maps one tool per `Cmd` variant, and this sprint adds and
  changes variants. **Building the server first would mean building it twice.**
- **No face detection and no auto reframe.** The user places the second camera by
  hand. The crop is what makes an automatic version possible later, and it is not
  that version.
- **No audio playback in the window.** The transport of EP-07 plays the picture in
  silence. The user still hears the exported file. In process audio needs
  `symphonia`, and that is the task that brings it in.

## Source

The user, on 2026-08-17, in two messages: the two camera vertical layout and the
path animation tool. Both are written in full in `docs/BACKLOG.md`. Decision `D2`
lives in `docs/KNOWLEDGE.md`.
