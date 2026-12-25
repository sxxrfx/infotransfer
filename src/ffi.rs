//! What the Mac side can call. Matches `app/core.h`.

use crate::command::{Core, Options, first_version, folder};
use crate::line;
use crate::reader::Status;
use serde_json::{Value, json};
use std::ffi::{CStr, CString, c_char, c_int};
use std::sync::{Arc, OnceLock};

static CORE: OnceLock<Arc<Core>> = OnceLock::new();

unsafe extern "C" {
    fn free(pointer: *mut c_char);
}

/// SAFETY: `text` must be null or a C string that lives through the call.
unsafe fn borrow<'a>(text: *const c_char) -> &'a str {
    if text.is_null() {
        return "";
    }
    unsafe { CStr::from_ptr(text) }.to_str().unwrap_or("")
}

fn hand_over(value: &Value) -> *mut c_char {
    CString::new(value.to_string()).unwrap_or_default().into_raw()
}

/// Starts everything. Returns 0, or 1 when another copy is already running.
///
/// # Safety
/// `voice` must be a C string. `native` must return a string made with
/// `malloc`; both functions must be callable from any thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn it_start(
    voice: *const c_char,
    silent: bool,
    native: extern "C" fn(*const c_char) -> *mut c_char,
    changed: extern "C" fn(),
) -> c_int {
    let folder = folder();
    let listener = match line::open(&folder) {
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => return 1,
        listener => listener,
    };
    let ask = move |request: &Value| {
        let request = CString::new(request.to_string()).unwrap_or_default();
        let answer = native(request.as_ptr());
        // SAFETY: the Mac side hands over a string from `malloc`, freed here once.
        let value = serde_json::from_str(unsafe { borrow(answer) }).unwrap_or(json!({ "ok": true }));
        unsafe { free(answer) };
        value
    };
    // SAFETY: promised by the caller.
    let voice = unsafe { borrow(voice) }.into();
    let options = Options { folder, voice, first_version: first_version(), silent };
    let core = Arc::new(Core::new(options, Box::new(ask), Arc::new(move || changed())));
    if CORE.set(core.clone()).is_err() {
        return 1;
    }
    // Without the control line the app still reads; only the command line is lost.
    if let Ok(listener) = listener {
        std::thread::spawn(move || line::listen(listener, core));
    }
    0
}

/// # Safety
/// `request` must be a C string holding JSON. Free the answer with `it_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn it_command(request: *const c_char) -> *mut c_char {
    // SAFETY: promised by the caller.
    let request = serde_json::from_str(unsafe { borrow(request) }).unwrap_or_default();
    hand_over(&CORE.get().map_or(json!({ "ok": false }), |core| core.run(&request)))
}

#[unsafe(no_mangle)]
pub extern "C" fn it_state() -> *mut c_char {
    hand_over(&CORE.get().map_or(json!({ "ok": false }), |core| core.state()))
}

/// # Safety
/// `text` must come from this library and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn it_free(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: promised by the caller.
        drop(unsafe { CString::from_raw(text) });
    }
}

/// The few values that change many times a second.
#[repr(C)]
#[derive(Default)]
pub struct Look {
    /// 0 idle, 1 starting, 2 reading, 3 paused.
    status: u32,
    from: u32,
    to: u32,
    level: f32,
}

#[unsafe(no_mangle)]
pub extern "C" fn it_look() -> Look {
    let Some(core) = CORE.get() else { return Look::default() };
    let now = core.reader.snapshot();
    let word = now.word.unwrap_or_default();
    let status = match now.status {
        Status::Idle => 0,
        Status::Starting => 1,
        Status::Reading => 2,
        Status::Paused => 3,
    };
    Look { status, from: word.start as u32, to: word.end as u32, level: now.level }
}

/// A new capture begins; its number goes back with `read`.
#[unsafe(no_mangle)]
pub extern "C" fn it_begin() -> u64 {
    CORE.get().map_or(0, |core| core.reader.begin())
}

#[unsafe(no_mangle)]
pub extern "C" fn it_is_current(request: u64) -> bool {
    CORE.get().is_some_and(|core| core.reader.is_current(request))
}

/// # Safety
/// `request` must be a C string holding JSON, the same as for `read`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn it_prepare(request: *const c_char) {
    if let Some(core) = CORE.get() {
        // SAFETY: promised by the caller.
        core.prepare(&serde_json::from_str(unsafe { borrow(request) }).unwrap_or_default());
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn it_command_line() -> c_int {
    let words: Vec<String> = std::env::args_os().skip(1).map(|w| w.to_string_lossy().into_owned()).collect();
    line::command_line(&words)
}

/// The folder for settings and sockets; the string lives as long as the app.
#[unsafe(no_mangle)]
pub extern "C" fn it_folder() -> *const c_char {
    static FOLDER: OnceLock<CString> = OnceLock::new();
    FOLDER.get_or_init(|| CString::new(folder().to_string_lossy().as_bytes()).unwrap_or_default()).as_ptr()
}
