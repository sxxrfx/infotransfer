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

/// A file whose place is given from the folder of this program.
fn beside(name: &str) -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name(name)
}
