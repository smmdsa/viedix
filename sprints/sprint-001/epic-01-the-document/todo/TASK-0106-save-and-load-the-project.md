---
id: TASK-0106
title: Save and load the project as JSON
epic: EP-01
work: S
eye: NONE
owner: agent
blocked-by:
  - TASK-0105
refs:
  - CLAUDE.md
---

# TASK-0106 — Save and load the project as JSON

## Why

A project that lives in memory only cannot survive a crash, and the decode work in
EP-02 will crash. The document is already `serde`, so this task costs little and it
pays on the first panic.

## What to do

1. Write `Document::save(path)` and `Document::load(path)` in `core`.
2. Add a `version` field at the top of the file. Refuse an unknown version with a
   typed error that names the version it found.
3. Store source paths as written. Do not resolve them to absolute paths.
4. Write the file to a temporary name, then rename it. A partial write must not
   destroy the last good project.

## Done when

- A round trip test saves a document with three clips, loads it, and the two
  documents are equal.
- A load of a file with `version: 999` returns an error and names 999.
- A killed process during a save leaves the previous file intact. Check the rename
  order by reading the code once.

## Not covered

- No autosave timer. That belongs to `app`, and it calls this method.
- No migration between versions. There is one version today.
- No media relink. A moved source file fails to open, and that is correct for now.
