# SPRINTS — the board

> **This file is the big picture. The folder tree is the truth.**
>
> A task file lives in exactly one state folder, and that folder IS its state. No
> file stores a status, a percentage, or a count. Run the tool and it computes the
> board from the tree:
>
> ```bash
> node tools/sprint.mjs board      # the whole picture
> node tools/sprint.mjs next       # the first task you can start now
> node tools/sprint.mjs eye        # what waits on the user's eyes RIGHT NOW
> node tools/sprint.mjs check      # validate the tree; exit 1 on any error
> ```
>
> 🔴 **Never write progress into this file.** A stored number rots in silence, and
> then it reads as a measurement.

---

## Why a folder and not a tracker tool

The state of the work lives next to the work, in git. A task moves with `git mv`,
so the history shows when it moved and which commit moved it. A review of a task is
a diff. No account, no sync, no second list.

## The layout

```text
sprints/
├── sprints.md                          this file — the big picture
└── sprint-001/
    ├── sprint-001.md                   scope, objectives, definition of done
    └── epic-01-the-document/
        ├── epic-01-the-document.md     goal, technical sheet, task table, verdicts
        ├── todo/                       TASK-0101-....md
        ├── in-progress/
        └── done/
```

| level | file | what it holds |
|---|---|---|
| board | `sprints/sprints.md` | every sprint, and the rules |
| sprint | `sprint-NNN/sprint-NNN.md` | scope, objectives, open decisions, done rule |
| epic | `epic-NN-slug/epic-NN-slug.md` | goal, technical sheet, task table, verdicts |
| task | `{todo,in-progress,done}/TASK-NNNN-slug.md` | one unit of work, with its spec |

`TASK-NNNN`: the first two digits give the epic, the last two give the order.
`TASK-0207` is the seventh task of epic 02.

## The two sizes, and why there are two

Every task carries two sizes. One measures the agent's cost. One measures yours.

| `work` | meaning |
|---|---|
| `XS` | minutes. One line, one constant, one field |
| `S` | under an hour. One function, one struct, one document |
| `M` | a session. Several files, one new `Cmd`, one new panel |
| `L` | more than a session. A new crate, or a design that does not exist yet |
| `XL` | split it. An `XL` task is a task that nobody scoped |

| `eye` | meaning |
|---|---|
| `NONE` | `cargo test` or `cargo clippy` closes it. No human must look |
| `GLANCE` | one frame closes it. A preview PNG, or one exported still |
| `RUN` | the user must scrub, play, or watch the exported file end to end |

🔑 **The second axis exists because a video editor cannot prove itself with tests.**
A green test says the EDL arithmetic holds. It says nothing about drift, about
audio sync, about scrub feel, or about a washed-out color range. Those live in the
user's eye only. A board that counts effort alone lets the agent stack work that
nobody can validate.

**Which side of the axis a task lands on is a design fact, not a mood.** Anything
that only touches `core` is `NONE` by construction, because `core` holds no pixels.
Anything that reaches `render` is `GLANCE` at best.

## Two more fields, and why they are not the same as `eye`

| field | values | meaning |
|---|---|---|
| `owner` | `agent` (default) · `user` | WHO does the work |
| `due` | a date | the work has a deadline outside this repo |

⚠️ **`owner` and `eye` answer different questions.** `eye` says who CLOSES a task.
`owner` says who DOES it. A GPU driver install needs no eye at all, and the agent
still cannot do it. `next` skips `owner: user` tasks and reports them first, so
they cannot go quiet.

A `due` date outranks the epic order inside `next`.

## 🔴 THE THREE ARTIFACTS — preview green is not export green

This project renders the same frame down two different paths. They share the GPU
composite and they split at readback.

| artifact | how you get it | who sees it |
|---|---|---|
| preview frame | scrub in the app, or `preview.frame_at` over MCP | the agent, and you |
| exported 16:9 file | `render.export` → readback → `ffmpeg.exe` → mp4 | you, on a monitor |
| exported 9:16 file | the same, with the vertical canvas | you, on a phone |

**A task that touches `render` or `media` names WHICH artifact it checked.** Four
faults live at that seam and none of them shows up in the preview:

1. Color range and matrix. The preview draws in the swapchain space. The encoder
   tags BT.709 or BT.601, full or limited. Wrong tags make the file look washed out.
2. Aspect fit. A clip that fills 16:9 crops in 9:16. Text that fits a wide canvas
   runs off a tall one.
3. Frame timing. The preview drops frames and stays usable. The export must not.
4. Audio. The preview can play silence and still look right.

📌 **The 9:16 export is not a variant of the 16:9 export. It is a second artifact.**
A `Done when` that names only one of them leaves the other untested by design.

## The rules

1. **The folder is the state.** Move a task with the tool, never by hand.
2. **One task, one file.** If a task needs two verdicts, it is two tasks.
3. **A task names what it does NOT cover.** Every task file ends with that section.
4. **A task cites evidence.** A line of code, a measurement, or a frame.
5. **A task with `eye: RUN` cannot close without a human verdict.** A green test is
   not a working editor.
6. **An epic sheet never tracks progress.** It holds the goal, the technical sheet,
   the task titles with their sizes, and the verdicts. Progress comes from the tree.
7. **Work in progress stays under three tasks.** The checker warns above that.
8. **All content is English, in ASD-STE100 Simplified Technical English.**

## The state machine

```text
todo ──start──> in-progress ──done──> done
                     └──back──> todo
```

```bash
node tools/sprint.mjs start TASK-0104     # todo -> in-progress
node tools/sprint.mjs done  TASK-0104     # in-progress -> done
node tools/sprint.mjs back  TASK-0104     # in-progress -> todo
```

A task is READY when it sits in `todo`, every task in its `blocked-by` list is
done, and no open decision blocks it. `next` returns the first ready task, and it
skips the rest with the reason.

## The sprints

| sprint | title | status | epics | source |
|---|---|---|---|---|
| `sprint-001` | Cut one clip and export it twice | 🟢 active | 3 | `CLAUDE.md` |
| `sprint-002` | One source, two cameras, and movement | 🟢 active | 3 | the user, 2026-08-17 |

### 🔴 Two sprints run at once, and that is on purpose

**The board computes across every sprint.** `next` walks the whole tree, so a sprint
that waits on the user does not stop the one that does not.

Sprint 001 met its objective on 2026-08-17 and **two tasks stay open in it, both
`owner: user`**. Holding sprint 002 shut until a person installs a driver and
records a clip would buy nothing and cost every hour in between.

⚠️ **A sprint closes when its own tasks are done, never because another one
opened.** Sprint 001 closes on `TASK-0102` and `TASK-0208`.

### What comes after sprint 002

Text with `cosmic-text` and `glyphon`, transitions, and the MCP server.

🔑 **The MCP server goes last, and the reason is structural.** `CLAUDE.md` maps one
MCP tool onto one `Cmd` variant. Sprint 002 adds a variant for the crop and changes
the keyframe ones. **A server built before them is a server built twice.**

Text is independent of everything in sprint 002, so moving it costs nothing.

## What this system does not do

- It does not estimate dates. A size is not a promise.
- It does not measure whether a task was the right task.
- It does not close a task. `sprint check` reads the SHAPE of the tree. A person
  closes a task.
- It does not watch a video. `sprint eye` counts verdicts. It never says a verdict
  was right.
