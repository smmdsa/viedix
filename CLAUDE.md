# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Status

No Rust code exists yet. `TASK-0101` creates the workspace. This file states the
target architecture; update each section when the code lands.

The session and sprint system runs today. See "Session workflow" below.

## What this is

An ultra-light non-linear video editor in Rust. Target user: one person who cuts
short-form content and trailers. The same project must export 16:9 and 9:16.

An embedded MCP server drives the live editing session. Claude edits the project
that the user watches on screen.

## Commands

```bash
cargo run -p vedit-app                  # start the editor
cargo build --release                   # build the release binary
cargo test --workspace                  # run all tests
cargo test -p vedit-core edl::split     # run one test by name
cargo test -p vedit-core -- --nocapture # run tests and show stdout
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

`ffmpeg.exe` must sit on `PATH`. The app calls the CLI through `ffmpeg-sidecar`.
Run `ffmpeg -version` first when decode or export fails.

## Session workflow

### 🔴 Start Claude Code IN this directory

```bash
cd /mnt/e/video-editor && claude
```

**Not from `/mnt/e`.** Claude Code keys a session to the directory it starts in,
and three things follow that key:

| what | started in `/mnt/e/video-editor` | started in `/mnt/e` |
|---|---|---|
| project memory | `projects/-mnt-e-video-editor/memory/` | lands in `projects/-mnt-e/`, mixed with every other project on the drive |
| `.claude/settings.json` | the project root, so the deny list applies | a subdirectory of the root |
| `CLAUDE.md` | the project instructions | a file that happens to be nearby |
| the three skills | project skills | directory-scoped, and only while you touch files under `video-editor/` |

Measured on 2026-08-17: the first sessions ran from `/mnt/e`, and this project's
memories landed under the `-mnt-e` key next to the transcript. They were moved.
`/mnt/e/snake-outbreak/files` has its own key for the same reason.

### The skills

Two project skills bookend a work session. Run `/start-session` at the start and
`/close-session` at the end. The third skill, `/sprint`, drives the board.

```bash
node tools/sprint.mjs board      # the committed work, computed from the tree
node tools/sprint.mjs next       # the first task you can start now
node tools/sprint.mjs eye        # built and not seen by a human
node tools/sprint.mjs check      # validate the tree; exit 1 on any error
node tools/sprint.mjs help       # every command and every flag

# New work enters the board through the tool, never by hand. The id is computed.
node tools/sprint.mjs new task --epic EP-07 --title "..." --work S --eye RUN
node tools/sprint.mjs new epic --sprint sprint-002 --title "..."
node tools/sprint.mjs new sprint --title "..."
```

| artefact | answers |
|---|---|
| `sprints/` | what we committed, and its state. **The only authority on active work** |
| `sprints/sprints.md` | the rules of the board |
| `docs/sessions/` + `docs/session-log.md` | what happened, per session |
| `.system/journal.jsonl` | what the user closed by looking. Append only |
| `docs/BACKLOG.md` | what sits outside the sprint. A pointer, not a board. Cap 200 lines |
| `docs/KNOWLEDGE.md` | durable knowledge, each entry with its measurement |

🔑 **The board never stores progress. It computes it from the folder tree.** A task
file lives in exactly one of `todo/`, `in-progress/`, or `done/`, and that folder is
its state. Move a task with the tool, never by hand.

Every task carries two sizes: `work` measures the agent's cost, `eye` measures the
user's. **A task with `eye: RUN` or `eye: GLANCE` never closes without a human
verdict**, because no test in this repo can see a frame. `sprints/sprints.md` holds
the full rule, including the three artifacts: a preview frame, the 16:9 file, and
the 9:16 file are three separate checks.

Three open decisions block work today: `D1` (own engine or GES), `D2` (VFR), and
`D3` (encoder). They live in `docs/BACKLOG.md`. **The user answers them.**

## Workspace layout

| Directory        | Package        | Owns                                                         |
| ---------------- | -------------- | ------------------------------------------------------------ |
| `crates/core`    | `vedit-core`   | EDL types, `Cmd` enum, apply and undo, `Ticks`, project I/O   |
| `crates/media`   | `vedit-media`  | probe, decode, frame cache, audio decode and resample         |
| `crates/render`  | `vedit-render` | wgpu composition, text with `cosmic-text` + `glyphon`, export |
| `crates/app`     | `vedit-app`    | egui UI, timeline canvas, playback transport. Binary `vedit`  |
| `crates/mcp`     | `vedit-mcp`    | `rmcp` server, one tool per `Cmd`, preview frames             |

Every package carries the `vedit-` prefix on purpose. A package named `core`
shadows the `core` crate of the language at every call site.

`vedit-core` must not depend on `app`, `render`, or `media`. Keep it free of GPU
and codec types. This rule keeps the document testable without hardware, and it
keeps the document out of decision `D1`.

**The build enforces the rule.** `crates/core/tests/dependencies.rs` reads the
manifest and fails when the dependency list grows past `serde`, `serde_json`, and
`thiserror`. A fourth test feeds the checker a broken manifest, so the checker
cannot pass by being blind.

## The command bus — the one rule that matters

Every mutation of the project passes through one serializable enum. The UI never
touches the document. The MCP server never touches the document. Both send a
`Cmd`.

```rust
#[derive(Serialize, Deserialize)]
enum Cmd {
    AddClip { track: TrackId, source: PathBuf, at: Ticks },
    TrimClip { clip: ClipId, r#in: Ticks, out: Ticks },
    SplitClip { clip: ClipId, at: Ticks },
    AddText { track: TrackId, text: String, at: Ticks, dur: Ticks, style: TextStyle },
    SetKeyframe { clip: ClipId, prop: Prop, t: Ticks, value: Value, ease: Ease },
}

impl Document {
    fn apply(&mut self, cmd: Cmd) -> Result<Undo>;
}
```

`apply` returns the inverse command. The undo stack holds inverse commands only.
Autosave writes the command log. The MCP tool schema maps 1:1 onto `Cmd`.

If you add a feature, add a `Cmd` variant first. Never add a mutating method to
the UI or to the MCP layer.

## Time

Time is `Ticks(i64)` in base 90000. Never use `f64` for a timeline position.
Float drift on a timeline costs days of debug work later.

Convert to frames only at the render and export edges. Keep the conversion in
one function per crate.

## Canvas and aspect — 16:9 and 9:16 from one project

The canvas size is a render parameter, not a document field. One EDL renders to
both aspects.

- Store every clip transform in normalized canvas space, range 0.0 to 1.0.
- Each clip holds a `FitMode`: `Cover`, `Contain`, or `Stretch`.
- Each clip can hold a per-aspect transform override, keyed by `Aspect`.
- The renderer takes `(Document, Aspect, size)` and returns frames.

Export presets: `1920x1080` for 16:9 and `1080x1920` for 9:16. A render or an
MCP preview call must name the aspect. Never bake pixel coordinates into a clip.

## Render and export path

1. `media` decodes to RGBA and uploads to a wgpu texture.
2. `render` composites clips, transforms, text, and keyframes on the GPU.
3. Export reads the frames back and pipes them to `ffmpeg.exe` on stdin as
   `-f rawvideo`.
4. Audio renders on a separate path. `ffmpeg` muxes both at the end.

Move to NVENC in-process only after the sidecar path works end to end.

## MCP server

The server runs inside the app over HTTP on localhost. It is not a separate
process. This lets Claude act on the live session.

Tools:

- `project.state` — return the full EDL
- `media.probe` — duration, fps, resolution, VFR flag
- `timeline.add_clip`, `clip.trim`, `clip.split`, `text.add`, `keyframe.set`
- `preview.frame_at(t, aspect) -> PNG`
- `render.export(aspect, preset)`

`preview.frame_at` is the tool that makes the rest work. Without it Claude edits
a JSON blind.

## Known traps

- **VFR**: phone and OBS captures use a variable frame rate. Normalize to CFR at
  import, or store the real PTS. Do not ignore this.
- **Seek**: decode from the previous GOP keyframe. Cache hard, or the scrub
  stalls.
- **Color**: BT.709 against BT.601, and full against limited range. Wrong tags
  cause the washed-out look.
- **ffmpeg on Windows**: start with `ffmpeg-sidecar`. Move to `ffmpeg-next` plus
  vcpkg later, and only if you need it.
- **License**: ffmpeg GPL against LGPL matters if this ships as a paid product.

## Reference

Read the Gyroflow source. It uses Rust, egui, wgpu, and ffmpeg. It already
solves the decode → GPU → encode path.
