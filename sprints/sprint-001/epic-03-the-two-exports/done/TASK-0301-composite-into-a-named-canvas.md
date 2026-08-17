---
id: TASK-0301
title: Composite the timeline into a named canvas
epic: EP-03
work: M
eye: GLANCE
owner: agent
blocked-by:
  - TASK-0202
refs:
  - CLAUDE.md
---

# TASK-0301 — Composite the timeline into a named canvas

## Why

This is the task that makes the two exports one code path. `CLAUDE.md` fixes the
signature: the renderer takes `(Document, Aspect, size)`. The canvas is a parameter,
never a document field.

**If the canvas leaks into the document, the 9:16 export becomes a second renderer,
and the two drift apart on the first feature that follows.**

## What to do

1. Write `render::composite(&Document, Aspect, size, t: Ticks) -> Texture`.
2. Map every normalized transform to the target canvas. Apply the clip `FitMode`.
3. Read the per-aspect override when it exists, and fall back to the base transform.
4. Render into an offscreen texture, not into the swapchain. The preview and the
   export both read this texture.

## Done when

- **Artifact checked: two preview frames, one per aspect.** State that in the note.
- The same project at the same tick composites to 1920x1080 and to 1080x1920, and
  the user looks at both and writes a verdict.
- A `Cover` clip fills both canvases with no letterbox. A `Contain` clip letterboxes
  in both.
- `grep` finds no pixel size inside `core`.

## Not covered

- **This says nothing about the exported file.** The readback and the encoder come
  next.
- No text and no keyframes.
- No blending between tracks beyond simple over. Transitions wait for sprint 002.
