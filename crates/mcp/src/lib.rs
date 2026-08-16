//! The embedded MCP server.
//!
//! The server runs inside the app, over HTTP on localhost. It is not a separate
//! process, so it acts on the live session that the user watches.
//!
//! **Every tool wraps one command, and adds no logic.** A tool that validates,
//! computes, or repairs something is a tool that will disagree with the UI.
//!
//! `preview.frame_at(t, aspect) -> PNG` is the tool that makes the rest work.
//! Without it, the agent edits a JSON blind.
//!
//! The crate is empty today. The server arrives in sprint 002, after the command
//! bus exists.
