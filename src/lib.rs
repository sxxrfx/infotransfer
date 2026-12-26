pub mod app;
pub mod command;
pub mod eyes;
pub mod face;
pub mod hands;
pub mod line;
pub mod login;
pub mod mac;
pub mod math;
pub mod memory;
pub mod numbers;
pub mod page;
pub mod player;
pub mod reader;
pub mod settings;
pub mod sight;
pub mod sound;
pub mod speaker;
pub mod stage;
pub mod text;
pub mod voice;
pub mod words;

#[global_allocator]
static MEMORY: memory::Memory = memory::Memory;

/// Something inside the app, by its place in `Contents`. The path is a plain
/// one: with ".." in it macOS takes the window program for this one.
fn inside(name: &str) -> std::path::PathBuf {
    let program = std::env::current_exe().and_then(std::fs::canonicalize).unwrap_or_default();
    program.ancestors().nth(2).map(|contents| contents.join(name)).unwrap_or_default()
}
