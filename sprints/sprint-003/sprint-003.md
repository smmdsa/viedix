---
id: sprint-003
title: Proxies, text and the MCP server
status: planned
---

# sprint-003 — PROXIES, TEXT AND THE MCP SERVER

## Objective

The editor plays every source smoothly, draws text, and Claude can drive the live
session.

## Why these and not others

**`EP-08` Proxies comes from the user, on 2026-08-18.** They played a phone capture
in the preview and it stuttered. Their words: *"esta mejor igualmente no son la
prioridad los rec desde el telefono, ahora va un poco mejor, podemos dejarlo como
tarea para siguiente sprint la de generar proxies"*.

**It is the only epic committed here today.** The other two below are forecast in
`docs/BACKLOG.md` and are not planned yet. A sprint sheet that listed them as if
they were would be a sheet that lies.

## Epics

| id | title | work | eye | state |
|---|---|---|---|---|
| `EP-08` | Proxies | M | RUN | committed |
| — | Text with `cosmic-text` and `glyphon` | ? | ? | forecast |
| — | The embedded MCP server | ? | ? | forecast |

🔑 **The MCP server goes last on purpose, and not by priority.** It maps one tool
per `Cmd` variant. Sprint 002 adds one variant and changes others, so building it
earlier is building it twice.

## Out of scope

- **No transitions.** They are named in `docs/BACKLOG.md` and nothing depends on
  them yet.
- **No in-process NVENC.** The sidecar path works end to end, and `CLAUDE.md` says
  to move only after that.
