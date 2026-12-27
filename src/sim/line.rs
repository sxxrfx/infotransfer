//! No control line: tests ask the app itself. Whatever is not here is the real thing.

#[path = "../line.rs"]
#[allow(dead_code, reason = "the pretend ones hide some")]
mod real;
use serde_json::Value;
use std::{io, path::Path};

pub fn open(_: &Path) -> io::Result<()> {
    Ok(())
}
pub fn listen((): (), _: fn(&Value) -> Value) {}
