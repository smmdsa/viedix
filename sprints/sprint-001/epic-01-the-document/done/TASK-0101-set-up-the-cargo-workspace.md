---
id: TASK-0101
title: Set up the cargo workspace with its five crates
epic: EP-01
work: S
eye: NONE
owner: agent
refs:
  - CLAUDE.md
---

# TASK-0101 — Set up the cargo workspace with its five crates

## Why

The repository holds a plan and no code. `CLAUDE.md` names five crates and one
dependency rule: `core` must not depend on `app`, `render`, or `media`. A rule that
no build enforces is a comment.

## What to do

1. Create a virtual workspace at the root with members `core`, `media`, `render`,
   `app`, and `mcp`.
2. Set the Rust edition and one shared `[workspace.dependencies]` table.
3. Give `core` these dependencies only: `serde`, `serde_json`, `thiserror`.
4. Add `target/` and `*.mp4` to `.gitignore`.
5. Add a test in `core` that fails if the crate gains a GPU or codec dependency.
   Read `cargo metadata` in the test, or check `Cargo.toml` as text.

## Done when

- `cargo build --workspace` is green.
- `cargo clippy --workspace --all-targets -- -D warnings` is green.
- The dependency test fails when you add `wgpu` to `core/Cargo.toml`. Check it by
  hand once, then remove the line.

## Not covered

- No CI. This repo builds on one machine today.
- No release profile tuning. That belongs with the first export.
