---
id: TASK-0209
title: Slow the zoom down and build the pan the toolbar promises
epic: EP-02
work: S
eye: RUN
owner: agent
blocked-by:
  - TASK-0205
refs:
  - crates/app/src/timeline.rs
  - crates/app/src/main.rs
---

# TASK-0209 — Slow the zoom down and build the pan the toolbar promises

## Why

The user reported both on 2026-08-17, running the Windows build:

> "el zoom funciona con el detalle que en el timeline se ejecuta de forma muy
> acelerada, hacer un pequeño scroll hace un zoom in/out muy pronunciado lo que
> genera que te pierdas"

> "el movimiento panning en el time line no existe"

**The zoom.** `handle_input` applies one zoom step per REDRAW while the scroll
delta is non zero, and `smooth_scroll_delta` spreads one wheel notch over several
redraws. So one notch fires several steps of 20 percent each, and the view jumps
far enough that the user loses the place they were looking at.

**The pan.** 🔴 **The toolbar says `shift+wheel pans`, and it does not.** Holding
shift makes the window report the scroll on the HORIZONTAL axis, and the code
reads the vertical one only, so the branch never runs.

**That second one is the worse fault.** A missing feature costs a user a minute.
**A control the product claims to have costs them their trust in the other
labels**, and no test in this repo can catch a lie written in a string.

`TASK-0203` never asked for a pan. The claim on screen is what makes this a
defect and not a new feature.

## What to do

1. Read BOTH scroll axes. Pan on the horizontal one, and on the vertical one when
   shift is held.
2. Add a second way to pan that no platform can take away: drag with the middle
   button.
3. Zoom once per wheel notch, not once per redraw. Add the scroll into an
   accumulator and take one step when it passes a threshold.
4. Soften the step, so a notch changes the view by a little and not by a fifth.
5. Make the toolbar name only the controls that exist.

## Done when

- **Artifact checked: the live app under the user's hand.** State it in the note.
- The user turns the wheel and reports that the view no longer runs away.
- The user pans the timeline and reports that it moves.
- A test drives one notch through the input path and asserts it produces exactly
  one zoom step. **The fault was one notch making several steps, so the test must
  count steps and not merely check that the zoom changed.**
- Every control the toolbar names is one the app answers.

## Not covered

- No horizontal scroll bar, and no minimap of the whole timeline.
- No zoom to fit on a key. `TimelineView::fit` exists and nothing calls it after
  the first frame.
- This does not touch the playhead drag, which the user already passed.
