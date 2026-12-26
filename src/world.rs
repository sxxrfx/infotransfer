//! Threads, time, files and other programs, the way the core uses them. Tests
//! put `sim` in this place: a pretend Mac, where an hour takes a moment.

pub use std::sync::atomic::{AtomicBool, AtomicBool as Flag, AtomicU64, AtomicUsize};
pub use std::sync::{Mutex, MutexGuard, OnceLock as Once, mpsc};
pub use std::time::Instant;
pub use std::env::var_os;
pub use std::{fs, process, thread};
