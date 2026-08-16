//! The editor shell.
//!
//! The UI reads the document and sends commands. **It never writes a field of
//! the document.** The timeline is a custom canvas, which is why `CLAUDE.md`
//! picks an immediate mode toolkit.
//!
//! The window arrives in `TASK-0203`. Today this binary reports the state of the
//! workspace, so `cargo run -p vedit-app` says something true.

fn main() {
    println!(
        "vedit {} — the workspace builds.",
        env!("CARGO_PKG_VERSION")
    );
    println!("No window yet. TASK-0203 draws the timeline.");
    println!("Run `node tools/sprint.mjs next` to see the next task.");
}
