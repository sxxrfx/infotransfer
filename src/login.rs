//! Opening the app at login. Runs in a short-lived child of the app, because
//! the library for this would otherwise stay in memory.

use std::ffi::{CStr, c_char, c_void};

type Object = *mut c_void;

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Object;
    fn sel_registerName(name: *const c_char) -> *const c_void;
    fn objc_msgSend();
}

const ENABLED: isize = 1;

/// Sends a message that takes one pointer and answers with a number or a pointer.
///
/// # Safety
/// `to` must be null or an object that has this method.
unsafe fn send(to: Object, name: &CStr) -> isize {
    // SAFETY: `status` and `mainAppService` ignore the extra pointer; the two
    // others take a place for an error, which may be null.
    unsafe {
        let send: extern "C" fn(Object, *const c_void, Object) -> isize = std::mem::transmute(objc_msgSend as *const c_void);
        send(to, sel_registerName(name.as_ptr()), std::ptr::null_mut())
    }
}

/// Prints `on` or `off` after doing what `word` says: on, off or ask.
pub fn run(word: &str) -> i32 {
    // SAFETY: macOS has had this class and these methods since version 13.
    let status = unsafe {
        let app = send(objc_getClass(c"SMAppService".as_ptr()), c"mainAppService") as Object;
        match word {
            "on" => _ = send(app, c"registerAndReturnError:"),
            "off" => _ = send(app, c"unregisterAndReturnError:"),
            _ => {}
        }
        send(app, c"status")
    };
    println!("{}", if status == ENABLED { "on" } else { "off" });
    0
}
