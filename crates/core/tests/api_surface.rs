//! 🔴 The command bus rule, enforced by the build.
//!
//! `CLAUDE.md` states it: every mutation of the project passes through
//! `Document::apply`. The UI sends a command. The MCP server sends a command.
//! Neither one writes a field.
//!
//! **Undo, autosave, and the MCP tool schema all come out of that one method.**
//! The day a second public mutator appears, each of those three needs its own
//! copy of the rule, and the copies drift apart without anybody noticing.
//!
//! This test reads the source of the crate and lists every public method that
//! takes `&mut self`. Anything outside the allow list fails the build.

use std::fs;
use std::path::{Path, PathBuf};

/// Every public `&mut self` method this crate is allowed to expose.
///
/// `Document::apply` is the bus. The `UndoStack` methods mutate the HISTORY,
/// never the document: they hand their commands to `apply` like everybody else.
const ALLOWED: [(&str, &str); 5] = [
    ("Document", "apply"),
    ("UndoStack", "push"),
    ("UndoStack", "undo"),
    ("UndoStack", "redo"),
    ("UndoStack", "clear"),
];

/// One public method that takes `&mut self`.
#[derive(Debug, PartialEq, Eq)]
struct Mutator {
    /// The type the method sits on.
    target: String,
    /// The name of the method.
    name: String,
    /// Where to look.
    file: String,
    /// Which line.
    line: usize,
}

fn source_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.extend(source_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    files.sort();
    files
}

/// The type an `impl` block is for.
///
/// `impl Default for Transform {` targets `Transform`, not `Default`. A trait
/// method is not public API of the type in the sense this rule cares about, and
/// the trait name would hide the type that actually changes.
fn impl_target(line: &str) -> Option<String> {
    let rest = line.strip_prefix("impl ")?;
    let after_generics = rest
        .strip_prefix('<')
        .map_or(rest, |r| r.split_once("> ").map_or(r, |(_, tail)| tail));
    let target = after_generics
        .rsplit_once(" for ")
        .map_or(after_generics, |(_, tail)| tail);
    let name = target
        .split(['{', '<', ' '])
        .next()
        .unwrap_or_default()
        .trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Read the public `&mut self` methods out of one file.
fn mutators_in(path: &Path) -> Vec<Mutator> {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {path:?}: {e}"));
    // The tests below a `#[cfg(test)]` are not API. Cut there.
    let code = text.split("#[cfg(test)]").next().unwrap_or_default();
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let lines: Vec<&str> = code.lines().collect();
    let mut target = String::from("(no impl block)");
    let mut found = Vec::new();

    for (index, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        if let Some(name) = impl_target(line) {
            target = name;
            continue;
        }
        // `pub(crate) fn` never matches: the paren breaks the prefix.
        let normalized = line
            .replace("pub const fn ", "pub fn ")
            .replace("pub async fn ", "pub fn ")
            .replace("pub unsafe fn ", "pub fn ");
        let Some(after) = normalized.strip_prefix("pub fn ") else {
            continue;
        };
        // A signature can wrap. Read on until the argument list closes.
        let mut signature = String::from(after);
        let mut cursor = index;
        while !signature.contains(')') && cursor + 1 < lines.len() {
            cursor += 1;
            signature.push(' ');
            signature.push_str(lines[cursor].trim());
        }
        if !signature.contains("&mut self") {
            continue;
        }
        let name = signature
            .split(['(', '<'])
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
        found.push(Mutator {
            target: target.clone(),
            name,
            file: file.clone(),
            line: index + 1,
        });
    }
    found
}

#[test]
fn apply_is_the_only_public_mutator_of_the_document() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = source_files(&src);
    assert!(!files.is_empty(), "found no source file under {src:?}");

    let mut unexpected = Vec::new();
    let mut seen = Vec::new();
    for file in &files {
        for mutator in mutators_in(file) {
            let pair = (mutator.target.as_str(), mutator.name.as_str());
            if ALLOWED.contains(&pair) {
                seen.push((mutator.target.clone(), mutator.name.clone()));
            } else {
                unexpected.push(mutator);
            }
        }
    }

    assert!(
        unexpected.is_empty(),
        "a public method outside the allow list takes `&mut self`:\n{}\n\n\
         Every change to the project must go through `Document::apply`, so that undo,\n\
         autosave, and the MCP tools see it. Add a `Cmd` variant instead. If the method\n\
         truly belongs in the API, add it to ALLOWED in this test and say why.",
        unexpected
            .iter()
            .map(|m| format!("  {}::{} at {}:{}", m.target, m.name, m.file, m.line))
            .collect::<Vec<_>>()
            .join("\n")
    );

    assert!(
        seen.iter().any(|(t, n)| t == "Document" && n == "apply"),
        "the scanner found no `Document::apply`. The rule cannot hold if the checker \
         cannot see the one method it exists to protect."
    );
}

/// 🔴 The checker must be able to fail.
///
/// A checker that cannot go red is a green light that measures nothing. This
/// test runs the scanner over a source file that breaks the rule.
#[test]
fn the_checker_is_not_blind() {
    let sample = "\
impl Document {
    pub fn apply(&mut self, cmd: Cmd) -> Result<Undo, EditError> { todo!() }

    pub fn set_title(&mut self, title: String) { self.title = title; }

    pub const fn set_flag(&mut self, on: bool) { self.flag = on; }

    pub fn tracks(&self) -> &[Track] { &self.tracks }

    pub(crate) fn push_track(&mut self, name: String) {}

    pub fn wrapped(
        &mut self,
        value: u8,
    ) {}
}

impl Default for Transform {
    fn default() -> Self { todo!() }
}
";
    let dir = std::env::temp_dir().join("vedit-api-surface-check");
    fs::create_dir_all(&dir).expect("the temporary directory must exist");
    let path = dir.join("sample.rs");
    fs::write(&path, sample).expect("the sample must be written");

    let found = mutators_in(&path);
    let names: Vec<&str> = found.iter().map(|m| m.name.as_str()).collect();

    assert_eq!(
        names,
        ["apply", "set_title", "set_flag", "wrapped"],
        "the scanner missed a public mutator, or counted one that is not public"
    );
    assert!(
        found.iter().all(|m| m.target == "Document"),
        "the scanner lost the impl block it was reading"
    );
    fs::remove_file(&path).ok();
}
