pub mod command;
pub mod ffi;
pub mod line;
pub mod math;
pub mod memory;
pub mod numbers;
pub mod page;
pub mod player;
pub mod reader;
pub mod settings;
pub mod sound;
pub mod speaker;
pub mod text;
pub mod voice;
pub mod words;

#[global_allocator]
static MEMORY: memory::Memory = memory::Memory;
