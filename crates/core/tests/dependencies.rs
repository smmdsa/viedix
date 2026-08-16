//! The dependency rule of `vedit-core`, enforced by the build.
//!
//! `CLAUDE.md` states the rule: `core` must not depend on `app`, `render`, or
//! `media`, and it must hold no GPU and no codec type. **A rule that no build
//! enforces is a comment.**
//!
//! The rule buys two things:
//!
//! 1. The document stays testable on a machine with no GPU and no `ffmpeg`.
//! 2. The document survives decision `D1`. Our own `wgpu` composite and
//!    GStreamer Editing Services send `media` and `render` to different places.
//!    This crate must not move with them.

/// The manifest, read at compile time. A change to it rebuilds this test.
const MANIFEST: &str = include_str!("../Cargo.toml");

/// Every dependency this crate is allowed to declare.
const ALLOWED: [&str; 3] = ["serde", "serde_json", "thiserror"];

/// Names that must never appear, with the reason to report when they do.
const BANNED: [(&str, &str); 12] = [
    (
        "wgpu",
        "a GPU type in the document breaks the headless test",
    ),
    (
        "egui",
        "the UI sends commands; it does not live in the document",
    ),
    (
        "eframe",
        "the UI sends commands; it does not live in the document",
    ),
    ("glyphon", "text shaping belongs to `render`"),
    ("cosmic-text", "text shaping belongs to `render`"),
    ("ffmpeg", "a codec in the document breaks the headless test"),
    ("gstreamer", "decision D1 must not reach this crate"),
    ("symphonia", "audio decode belongs to `media`"),
    ("cpal", "audio playback belongs to `app`"),
    (
        "rmcp",
        "the MCP server wraps commands; it does not define them",
    ),
    ("vedit-media", "core must not depend on a sibling crate"),
    ("vedit-render", "core must not depend on a sibling crate"),
];

/// Read the dependency names out of a Cargo manifest.
///
/// This reads text on purpose. `cargo metadata` reports the resolved graph, and
/// the rule is about what this crate DECLARES.
fn declared_dependencies(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut inside_dependencies = false;

    for raw in manifest.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if line.starts_with('[') {
            let section = line.trim_matches(['[', ']']);
            // A section such as `[dependencies.serde]` declares one name.
            let subtable = section
                .strip_prefix("dependencies.")
                .or_else(|| section.strip_prefix("dev-dependencies."))
                .or_else(|| section.strip_prefix("build-dependencies."));
            if let Some(name) = subtable {
                names.push(name.to_string());
                inside_dependencies = false;
                continue;
            }
            inside_dependencies = matches!(
                section,
                "dependencies" | "dev-dependencies" | "build-dependencies"
            );
            continue;
        }

        if !inside_dependencies {
            continue;
        }
        // `serde.workspace = true` and `serde = "1"` both name serde.
        if let Some((left, _)) = line.split_once('=') {
            let name = left.trim().split('.').next().unwrap_or_default().trim();
            if !name.is_empty() {
                names.push(name.to_string());
            }
        }
    }

    names.sort();
    names.dedup();
    names
}

#[test]
fn core_declares_only_the_allowed_dependencies() {
    for name in declared_dependencies(MANIFEST) {
        assert!(
            ALLOWED.contains(&name.as_str()),
            "`vedit-core` declares `{name}`, and the allow list holds only {ALLOWED:?}.\n\
             Move the work to `media`, `render`, or `app`. If the crate truly needs\n\
             `{name}`, change the list in this test and say why in the commit."
        );
    }
}

#[test]
fn core_names_no_gpu_and_no_codec() {
    let declared = declared_dependencies(MANIFEST);
    for (banned, reason) in BANNED {
        assert!(
            !declared.iter().any(|d| d.contains(banned)),
            "`vedit-core` declares `{banned}`: {reason}."
        );
    }
}

/// 🔴 The checker must be able to fail.
///
/// A checker that cannot go red is a green light that measures nothing. This
/// test feeds the parser a manifest that breaks the rule, and it asserts that
/// the parser sees the break.
#[test]
fn the_checker_is_not_blind() {
    const BROKEN: &str = "\
[package]
name = \"vedit-core\"

[dependencies]
serde.workspace = true
wgpu = \"0.19\"

[dependencies.gstreamer]
version = \"0.22\"

[dev-dependencies]
symphonia = \"0.5\"
";
    let declared = declared_dependencies(BROKEN);
    assert_eq!(declared, ["gstreamer", "serde", "symphonia", "wgpu"]);
    assert!(declared.iter().any(|d| !ALLOWED.contains(&d.as_str())));
}
