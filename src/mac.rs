//! The few parts of macOS that the resident program uses. None of them is AppKit.

use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::ffi::{c_char, c_void};
use std::ops::Range;
use std::ptr::null;
use std::sync::OnceLock;

type Raw = *const c_void;
#[repr(C)]
struct Pair<T>(T, T);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFTypeArrayCallBacks: c_void;
    static kCFBooleanTrue: Raw;
    static kCFRunLoopCommonModes: Raw;
    fn CFRetain(value: Raw) -> Raw;
    fn CFRelease(value: Raw);
    fn CFGetTypeID(value: Raw) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFStringCreateWithBytes(kind: Raw, bytes: *const u8, size: isize, encoding: u32, external: u8) -> Raw;
    fn CFStringGetLength(text: Raw) -> isize;
    fn CFStringGetCharacters(text: Raw, range: Pair<isize>, out: *mut u16);
    fn CFNumberGetTypeID() -> usize;
    fn CFNumberCreate(kind: Raw, number: isize, value: *const i64) -> Raw;
    fn CFNumberGetValue(value: Raw, number: isize, out: *mut i64) -> u8;
    fn CFArrayGetTypeID() -> usize;
    fn CFArrayCreate(kind: Raw, values: *const Raw, count: isize, calls: *const c_void) -> Raw;
    fn CFArrayGetCount(list: Raw) -> isize;
    fn CFArrayGetValueAtIndex(list: Raw, at: isize) -> Raw;
    fn CFDictionaryCreate(kind: Raw, keys: *const Raw, values: *const Raw, count: isize, k: *const c_void, v: *const c_void) -> Raw;
    fn CFDictionaryGetValue(all: Raw, key: Raw) -> Raw;
    fn CFMachPortCreateRunLoopSource(kind: Raw, port: Raw, order: isize) -> Raw;
    fn CFMachPortCreateWithPort(kind: Raw, port: u32, call: extern "C" fn(Raw, *mut c_void, isize, *mut c_void), context: Raw, free: Raw) -> Raw;
    fn CFMachPortInvalidate(port: Raw);
    fn CFRunLoopGetMain() -> Raw;
    fn CFRunLoopAddSource(on: Raw, source: Raw, mode: Raw);
    fn CFRunLoopRun();
    fn CFNotificationCenterGetDistributedCenter() -> Raw;
    fn CFNotificationCenterAddObserver(center: Raw, me: Raw, call: extern "C" fn(Raw, Raw, Raw, Raw, Raw), name: Raw, object: Raw, late: isize);
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: Raw) -> u8;
    fn AXUIElementGetTypeID() -> usize;
    fn AXUIElementCreateSystemWide() -> Raw;
    fn AXUIElementCreateApplication(app: i32) -> Raw;
    fn AXUIElementSetMessagingTimeout(element: Raw, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: Raw, name: Raw, out: *mut Raw) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(element: Raw, names: Raw, options: u32, out: *mut Raw) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(element: Raw, name: Raw, about: Raw, out: *mut Raw) -> i32;
    fn AXUIElementSetAttributeValue(element: Raw, name: Raw, value: Raw) -> i32;
    fn AXUIElementCopyElementAtPosition(root: Raw, x: f32, y: f32, out: *mut Raw) -> i32;
    fn AXUIElementGetPid(element: Raw, out: *mut i32) -> i32;
    fn AXValueGetTypeID() -> usize;
    fn AXValueCreate(kind: u32, value: *const c_void) -> Raw;
    fn AXValueGetValue(value: Raw, kind: u32, out: *mut c_void) -> u8;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn CGWindowListCopyWindowInfo(which: u32, window: u32) -> Raw;
    fn CGEventCreate(source: Raw) -> Raw;
    fn CGEventSourceFlagsState(source: i32) -> u64;
    fn CGEventCreateKeyboardEvent(source: Raw, key: u16, down: bool) -> Raw;
    fn CGEventSetType(event: Raw, kind: u32);
    fn CGEventSetFlags(event: Raw, flags: u64);
    fn CGEventGetFlags(event: Raw) -> u64;
    fn CGEventGetLocation(event: Raw) -> Pair<f64>;
    fn CGEventGetTimestamp(event: Raw) -> u64;
    fn CGEventSetTimestamp(event: Raw, at: u64);
    fn CGEventGetIntegerValueField(event: Raw, field: u32) -> i64;
    fn CGEventTapCreate(place: u32, order: u32, options: u32, events: u64, call: TapCall, context: *mut c_void) -> Raw;
    fn CGEventTapEnable(tap: Raw, on: bool);
    fn AEInstallEventHandler(class: u32, id: u32, call: extern "C" fn(Raw, Raw, isize) -> i16, context: isize, system: u8) -> i16;
    fn AEGetRegisteredMachPort() -> u32;
    fn AEProcessMessage(message: *mut c_void) -> i32;
}

unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
    fn dispatch_after_f(when: u64, queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
    fn dispatch_time(from: u64, nanoseconds: i64) -> u64;
    fn dispatch_queue_create(name: *const c_char, kind: *const c_void) -> *const c_void;
    fn dispatch_queue_attr_make_with_qos_class(kind: *const c_void, class: u32, priority: i32) -> *const c_void;
    fn clock_gettime_nsec_np(clock: u32) -> u64;
    fn dlsym(library: isize, name: *const c_char) -> *const c_void;
    fn kill(app: i32, signal: i32) -> i32;
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

// MARK: Places

/// A part of the screen, counted from the top left of the main one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "[[f64; 2]; 2]", into = "[[f64; 2]; 2]")]
#[repr(C)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl From<[[f64; 2]; 2]> for Rect {
    fn from([[x, y], [width, height]]: [[f64; 2]; 2]) -> Self {
        Rect { x, y, width, height }
    }
}
impl From<Rect> for [[f64; 2]; 2] {
    fn from(r: Rect) -> Self {
        [[r.x, r.y], [r.width, r.height]]
    }
}

pub type Point = [f64; 2];

impl Rect {
    pub fn right(&self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
    pub fn middle(&self) -> Point {
        [self.x + self.width / 2.0, self.y + self.height / 2.0]
    }
    pub fn holds(&self, [x, y]: Point) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn wider(&self, by: f64) -> Self {
        Rect { x: self.x - by, y: self.y - by, width: self.width + 2.0 * by, height: self.height + 2.0 * by }
    }
    pub fn union(&self, other: &Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect { x, y, width: self.right().max(other.right()) - x, height: self.bottom().max(other.bottom()) - y }
    }
    /// What two parts share, if anything.
    pub fn shared(&self, other: &Self) -> Option<Self> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (width, height) = (self.right().min(other.right()) - x, self.bottom().min(other.bottom()) - y);
        (width > 0.0 && height > 0.0).then_some(Rect { x, y, width, height })
    }
}

// MARK: Values

/// A value that macOS counts the users of.
#[derive(Debug)]
pub struct Ref(Raw);

// SAFETY: Core Foundation values and accessibility elements may be used from
// any thread, and nothing here changes one after it was made.
unsafe impl Send for Ref {}
unsafe impl Sync for Ref {}

impl Clone for Ref {
    fn clone(&self) -> Self {
        // SAFETY: `self` holds a live value.
        Ref(unsafe { CFRetain(self.0) })
    }
}
impl Drop for Ref {
    fn drop(&mut self) {
        // SAFETY: every `Ref` owns one count.
        unsafe { CFRelease(self.0) }
    }
}

const RECT: u32 = 3;
const RANGE: u32 = 4;
const LONG: isize = 4;

impl Ref {
    /// Takes over a value from a call that creates or copies.
    fn own(raw: Raw) -> Option<Self> {
        (!raw.is_null()).then_some(Ref(raw))
    }
    fn is(&self, kind: usize) -> bool {
        // SAFETY: `self` holds a live value.
        unsafe { CFGetTypeID(self.0) == kind }
    }
    pub fn from_text(text: &str) -> Self {
        const UTF8: u32 = 0x0800_0100;
        // SAFETY: the bytes are copied; valid UTF-8 always makes a string.
        Ref(unsafe { CFStringCreateWithBytes(null(), text.as_ptr(), text.len() as isize, UTF8, 0) })
    }
    pub fn from_number(value: usize) -> Self {
        // SAFETY: the number is copied.
        Ref(unsafe { CFNumberCreate(null(), LONG, &(value as i64)) })
    }
    pub fn from_list(values: &[&Ref]) -> Self {
        let raw: Vec<Raw> = values.iter().map(|v| v.0).collect();
        // SAFETY: the list keeps its own count of each value.
        Ref(unsafe { CFArrayCreate(null(), raw.as_ptr(), raw.len() as isize, &raw const kCFTypeArrayCallBacks) })
    }
    pub fn from_range(range: &Range<usize>) -> Option<Self> {
        let pair = [range.start as isize, range.len() as isize];
        // SAFETY: a range is two longs, which are copied.
        Ref::own(unsafe { AXValueCreate(RANGE, pair.as_ptr().cast()) })
    }
    pub fn from_point(point: Point) -> Option<Self> {
        // SAFETY: a point is two doubles, which are copied.
        Ref::own(unsafe { AXValueCreate(1, point.as_ptr().cast()) })
    }

    /// The letters of a text, counted the way macOS counts them.
    pub fn letters(&self) -> Option<Vec<u16>> {
        // SAFETY: the kind is checked, and the buffer has room for all letters.
        unsafe {
            if !self.is(CFStringGetTypeID()) {
                return None;
            }
            let mut out = vec![0; CFStringGetLength(self.0) as usize];
            CFStringGetCharacters(self.0, Pair(0, out.len() as isize), out.as_mut_ptr());
            Some(out)
        }
    }
    pub fn text(&self) -> Option<String> {
        self.letters().map(|l| String::from_utf16_lossy(&l))
    }
    pub fn number(&self) -> Option<i64> {
        let mut out = 0;
        // SAFETY: the kind is checked, and `out` is as large as asked for.
        unsafe { (self.is(CFNumberGetTypeID()) && CFNumberGetValue(self.0, LONG, &mut out) != 0).then_some(out) }
    }
    pub fn list(&self) -> Vec<Ref> {
        // SAFETY: the kind is checked; each value gets a count of its own.
        unsafe {
            if !self.is(CFArrayGetTypeID()) {
                return vec![];
            }
            (0..CFArrayGetCount(self.0)).map(|i| Ref(CFRetain(CFArrayGetValueAtIndex(self.0, i)))).collect()
        }
    }
    /// A value of a dictionary.
    fn at(&self, name: &str) -> Option<Ref> {
        // SAFETY: only called on dictionaries; the value gets a count of its own.
        unsafe {
            let found = CFDictionaryGetValue(self.0, Ref::from_text(name).0);
            (!found.is_null()).then(|| Ref(CFRetain(found)))
        }
    }
    pub fn rect(&self) -> Option<Rect> {
        let mut out = Rect::default();
        // SAFETY: the kind is checked, and a rectangle is four doubles.
        let filled = unsafe { self.is(AXValueGetTypeID()) && AXValueGetValue(self.0, RECT, (&raw mut out).cast()) != 0 };
        (filled && out.width > 0.0).then_some(out)
    }
    pub fn range(&self) -> Option<Range<usize>> {
        let mut out = [0isize; 2];
        // SAFETY: the kind is checked, and a range is two longs.
        let filled = unsafe { self.is(AXValueGetTypeID()) && AXValueGetValue(self.0, RANGE, out.as_mut_ptr().cast()) != 0 };
        (filled && out[0] >= 0 && out[1] >= 0).then(|| out[0] as usize..(out[0] + out[1]) as usize)
    }
    /// The same value, if it is a part of a window.
    pub fn element(self) -> Option<Ref> {
        // SAFETY: a plain question.
        let is = self.is(unsafe { AXUIElementGetTypeID() });
        is.then_some(self)
    }

    // MARK: Parts of windows

    pub fn app(app: i32) -> Ref {
        // SAFETY: always makes a value, for any number.
        Ref(unsafe { AXUIElementCreateApplication(app) })
    }
    fn everything() -> Ref {
        // SAFETY: always makes a value.
        Ref(unsafe { AXUIElementCreateSystemWide() })
    }
    /// Puts one question to an app. A value is only handed over when the answer is 0.
    fn question(ask: impl FnOnce(&mut Raw) -> i32) -> Option<Ref> {
        const CANNOT_COMPLETE: i32 = -25204;
        let (mut out, start) = (null(), now());
        let code = ask(&mut out);
        // An app that is gone says the same, but at once.
        if code == CANNOT_COMPLETE && now() - start > 200_000_000 {
            LATE.set(LATE.get() + 1);
        }
        if code == 0 { Ref::own(out) } else { None }
    }
    pub fn get(&self, name: &str) -> Option<Ref> {
        // SAFETY: writes one value.
        Ref::question(|out| unsafe { AXUIElementCopyAttributeValue(self.0, Ref::from_text(name).0, out) })
    }
    pub fn get_all(&self, names: &Ref) -> Vec<Ref> {
        // SAFETY: as above.
        let all = Ref::question(|out| unsafe { AXUIElementCopyMultipleAttributeValues(self.0, names.0, 0, out) });
        all.map(|all| all.list()).unwrap_or_default()
    }
    pub fn ask(&self, name: &str, about: &Ref) -> Option<Ref> {
        // SAFETY: as above.
        Ref::question(|out| unsafe { AXUIElementCopyParameterizedAttributeValue(self.0, Ref::from_text(name).0, about.0, out) })
    }
    /// Says whether the app knows this switch.
    pub fn turn_on(&self, name: &str) -> bool {
        // SAFETY: the call copies nothing and keeps nothing.
        unsafe { AXUIElementSetAttributeValue(self.0, Ref::from_text(name).0, kCFBooleanTrue) == 0 }
    }
    /// The part at a place, of one app or of whatever is in front there.
    pub fn hit(place: Point, only: Option<i32>) -> Option<Ref> {
        let root = only.map_or_else(Ref::everything, Ref::app);
        // SAFETY: as above.
        Ref::question(|out| unsafe { AXUIElementCopyElementAtPosition(root.0, place[0] as f32, place[1] as f32, out) })
    }
    pub fn owner(&self) -> i32 {
        let mut app = 0;
        // SAFETY: writes one number.
        unsafe { AXUIElementGetPid(self.0, &mut app) };
        app
    }
}

thread_local!(static LATE: Cell<u32> = const { Cell::new(0) });

/// How many questions of this thread got no answer in time.
pub fn late() -> u32 {
    LATE.get()
}

/// How long an app may take to answer one question.
pub fn set_patience(seconds: f32) {
    // SAFETY: a plain setting for this program.
    unsafe { AXUIElementSetMessagingTimeout(Ref::everything().0, seconds) };
}

// MARK: Permission

pub fn may_see_text() -> bool {
    // SAFETY: a plain question.
    unsafe { AXIsProcessTrusted() != 0 }
}
pub fn may_see_screen() -> bool {
    // SAFETY: a plain question.
    unsafe { CGPreflightScreenCaptureAccess() }
}
/// Lets macOS ask the user, which also puts the app on the list.
pub fn ask_to_see_text() {
    let name = Ref::from_text("AXTrustedCheckOptionPrompt");
    // SAFETY: a dictionary with one pair, which keeps its own counts.
    unsafe {
        let options = CFDictionaryCreate(null(), &name.0, &raw const kCFBooleanTrue, 1, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks);
        AXIsProcessTrustedWithOptions(options);
        CFRelease(options);
    }
}
pub fn ask_to_see_screen() {
    // SAFETY: a plain request.
    unsafe { CGRequestScreenCaptureAccess() };
}

// MARK: The screen

/// The first thing asked of the window server takes long, whatever it is.
pub fn meet_the_screen() {
    // SAFETY: a plain question.
    unsafe { CGEventSourceFlagsState(0) };
}
pub fn pointer() -> Point {
    // SAFETY: a null source is allowed.
    unsafe { Ref::own(CGEventCreate(null())).map_or([0.0; 2], |event| place(event.0)) }
}

/// SAFETY: only for live events.
unsafe fn place(event: Raw) -> Point {
    let Pair(x, y) = unsafe { CGEventGetLocation(event) };
    [x, y]
}

// The replacements for these old calls are in AppKit, which costs 10 MB.
fn find(name: &std::ffi::CStr) -> Raw {
    // SAFETY: -2 stands for every library that is loaded.
    unsafe { dlsym(-2, name.as_ptr()) }
}

/// Takes this program's place in the list of running apps. Without this macOS
/// gives it to the first program with windows that comes from the same app, and
/// opens a second copy after that one has ended.
pub fn sign_in() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let me = find(c"GetCurrentProcess");
        if !me.is_null() {
            // SAFETY: it has had this signature since Mac OS X 10.0.
            let me: extern "C" fn(*mut [u32; 2]) -> i32 = unsafe { std::mem::transmute(me) };
            me(&mut [0; 2]);
        }
    });
}

/// Ends one of our own programs, even when it hangs.
pub fn end(app: i32) {
    const AT_ONCE: i32 = 9;
    // 0 would mean every program that was started together with this one.
    if app > 0 {
        unsafe { kill(app, AT_ONCE) };
    }
}

/// The process number of the app in front, or 0.
pub fn front_app() -> i32 {
    let (front, number) = (find(c"GetFrontProcess"), find(c"GetProcessPID"));
    if front.is_null() || number.is_null() {
        return 0;
    }
    let (mut serial, mut app) = ([0u32; 2], 0i32);
    // SAFETY: both have had these signatures since Mac OS X 10.0.
    unsafe {
        let front: extern "C" fn(*mut [u32; 2]) -> i32 = std::mem::transmute(front);
        let number: extern "C" fn(*const [u32; 2], *mut i32) -> i32 = std::mem::transmute(number);
        if front(&mut serial) == 0 && number(&serial, &mut app) == 0 { app } else { 0 }
    }
}

pub struct Window {
    pub number: i64,
    pub app: i32,
    pub frame: Rect,
}

/// The ordinary windows on the screen, the front one first.
pub fn windows() -> Vec<Window> {
    const ON_SCREEN_WITHOUT_DESKTOP: u32 = 1 | 16;
    // SAFETY: hands over a list of dictionaries.
    let all = unsafe { Ref::own(CGWindowListCopyWindowInfo(ON_SCREEN_WITHOUT_DESKTOP, 0)) };
    let window = |w: &Ref| {
        let number = |of: &Ref, name| of.at(name).and_then(|v| v.number());
        let bounds = w.at("kCGWindowBounds")?;
        let side = |name| number(&bounds, name).map(|v| v as f64);
        let frame = Rect { x: side("X")?, y: side("Y")?, width: side("Width")?, height: side("Height")? };
        (number(w, "kCGWindowLayer")? == 0).then_some(())?;
        Some(Window { number: number(w, "kCGWindowNumber")?, app: number(w, "kCGWindowOwnerPID")? as i32, frame })
    };
    all.map(|all| all.list().iter().filter_map(window).collect()).unwrap_or_default()
}

// MARK: Keys

pub const KEY_DOWN: u32 = 10;
pub const KEY_UP: u32 = 11;
pub const FLAGS: u32 = 12;
pub const MOUSE_DOWN: u32 = 1;

pub const SHIFT: u64 = 1 << 17;
pub const CONTROL: u64 = 1 << 18;
pub const OPTION: u64 = 1 << 19;
pub const COMMAND: u64 = 1 << 20;
pub const FN: u64 = 1 << 23;

type TapCall = extern "C" fn(Raw, u32, Raw, *mut c_void) -> Raw;

#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub kind: u32,
    pub code: i64,
    pub flags: u64,
    pub repeats: bool,
    pub place: Point,
    /// Nanoseconds on the clock of `now`.
    pub at: u64,
}

/// The clock that events and sound are timed with, in nanoseconds.
pub fn now() -> u64 {
    const UPTIME: u32 = 8;
    // SAFETY: a plain question.
    unsafe { clock_gettime_nsec_np(UPTIME) }
}

fn describe(kind: u32, event: Raw) -> Event {
    // SAFETY: only called with live events.
    unsafe {
        let field = |id| CGEventGetIntegerValueField(event, id);
        Event { kind, code: field(9), flags: CGEventGetFlags(event), repeats: field(8) != 0, place: place(event), at: CGEventGetTimestamp(event) }
    }
}

/// A key event that never was on the keyboard, for the command line and tests.
pub fn keystroke(kind: u32, code: i64, flags: u64) -> Option<Event> {
    // SAFETY: the event is made here and released at the end.
    unsafe {
        let event = Ref::own(CGEventCreateKeyboardEvent(null(), code as u16, kind != KEY_UP))?;
        CGEventSetType(event.0, kind);
        CGEventSetFlags(event.0, flags);
        CGEventSetTimestamp(event.0, now());
        Some(describe(kind, event.0))
    }
}

struct Call {
    call: fn(Event) -> bool,
    port: Cell<Raw>,
    /// macOS says that a tap is off also when this program turned it off.
    on: Cell<bool>,
}

/// Watches the keyboard or the pointer in every app.
pub struct Tap {
    port: Ref,
    call: Box<Call>,
}

impl Tap {
    /// `call` runs on the main thread. When it says yes, no app gets the event;
    /// that needs `takes`, and so does the system's patience with this program.
    pub fn new(kinds: &[u32], takes: bool, call: fn(Event) -> bool) -> Option<Tap> {
        extern "C" fn pass(_: Raw, kind: u32, event: Raw, context: *mut c_void) -> Raw {
            // SAFETY: `context` is the box that lives as long as the tap.
            let this = unsafe { &*context.cast::<Call>() };
            const SWITCHED_OFF: u32 = 0xFFFF_FFFE;
            if kind >= SWITCHED_OFF {
                // SAFETY: the port is alive while its function is called.
                unsafe { CGEventTapEnable(this.port.get(), this.on.get()) };
                return event;
            }
            if (this.call)(describe(kind, event)) { null() } else { event }
        }
        let call = Box::new(Call { call, port: Cell::new(null()), on: Cell::new(true) });
        let events = kinds.iter().fold(0, |all, kind| all | 1 << kind);
        // SAFETY: the context lives in the `Tap`, which ends the port first.
        unsafe {
            let port = Ref::own(CGEventTapCreate(1, 0, u32::from(!takes), events, pass, (&raw const *call).cast_mut().cast()))?;
            call.port.set(port.0);
            listen(&port);
            Some(Tap { port, call })
        }
    }
    pub fn turn(&self, on: bool) {
        self.call.on.set(on);
        // SAFETY: the port is alive.
        unsafe { CGEventTapEnable(self.port.0, on) };
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        // SAFETY: after this the function is not called any more.
        unsafe { CFMachPortInvalidate(self.port.0) };
        self.call.port.set(null());
    }
}

/// Lets the main thread look after a port.
fn listen(port: &Ref) {
    // SAFETY: the run loop keeps its own count of the source.
    unsafe {
        if let Some(source) = Ref::own(CFMachPortCreateRunLoopSource(null(), port.0, 0)) {
            CFRunLoopAddSource(CFRunLoopGetMain(), source.0, kCFRunLoopCommonModes);
        }
    }
}

// MARK: Being an app

/// What macOS and the user can ask of an open app.
#[derive(Clone, Copy, PartialEq)]
pub enum Wish {
    Reopen,
    Quit,
}

/// Answers the messages that every app gets. AppKit does this in other apps;
/// without it the Finder would call this one "not responding".
pub fn answer_wishes(call: fn(Wish)) {
    static CALL: OnceLock<fn(Wish)> = OnceLock::new();
    extern "C" fn wished(_: Raw, _: Raw, wish: isize) -> i16 {
        let wish = [None, Some(Wish::Reopen), Some(Wish::Quit)][wish as usize];
        if let (Some(call), Some(wish)) = (CALL.get(), wish) {
            call(wish);
        }
        0
    }
    extern "C" fn message(_: Raw, message: *mut c_void, _: isize, _: *mut c_void) {
        // SAFETY: macOS hands over a whole message.
        unsafe { AEProcessMessage(message) };
    }
    let code = |text: &[u8; 4]| u32::from_be_bytes(*text);
    let _ = CALL.set(call);
    // SAFETY: the handlers and the port stay for as long as the program runs.
    unsafe {
        for (name, wish) in [(b"oapp", 0), (b"rapp", 1), (b"quit", 2)] {
            AEInstallEventHandler(code(b"aevt"), code(name), wished, wish, 0);
        }
        let port = CFMachPortCreateWithPort(null(), AEGetRegisteredMachPort(), message, null(), null());
        if let Some(port) = Ref::own(port) {
            listen(&port);
            std::mem::forget(port);
        }
    }
}

/// Calls back whenever another program announces this.
pub fn when_announced(name: &str, call: fn()) {
    extern "C" fn heard(_: Raw, call: Raw, _: Raw, _: Raw, _: Raw) {
        // SAFETY: the pointer was made below from a function of this type.
        let call: fn() = unsafe { std::mem::transmute(call) };
        call();
    }
    const AT_ONCE: isize = 4;
    // SAFETY: the center copies the name.
    unsafe { CFNotificationCenterAddObserver(CFNotificationCenterGetDistributedCenter(), call as Raw, heard, Ref::from_text(name).0, null(), AT_ONCE) };
}

/// Runs the main thread until the program ends.
pub fn run() {
    // SAFETY: called once, on the main thread.
    unsafe { CFRunLoopRun() };
}

// MARK: Later, and elsewhere

type Work = Box<dyn FnOnce() + Send>;

extern "C" fn perform(context: *mut c_void) {
    // SAFETY: the context is the box made in `wrap`, used once.
    unsafe {
        let pool = objc_autoreleasePoolPush();
        (*Box::from_raw(context.cast::<Work>()))();
        objc_autoreleasePoolPop(pool);
    }
}

fn wrap(work: impl FnOnce() + Send + 'static) -> *mut c_void {
    Box::into_raw(Box::new(Box::new(work) as Work)).cast()
}

/// Does something on the main thread, after what is already waiting there.
pub fn on_main(work: impl FnOnce() + Send + 'static) {
    // SAFETY: `perform` takes the box back.
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, wrap(work), perform) };
}

pub fn after(seconds: f64, work: impl FnOnce() + Send + 'static) {
    // SAFETY: as above.
    unsafe { dispatch_after_f(dispatch_time(0, (seconds * 1e9) as i64), &raw const _dispatch_main_q, wrap(work), perform) };
}

/// Does things one after the other, away from the main thread.
pub struct Lane(*const c_void);

// SAFETY: queues may be used from any thread.
unsafe impl Send for Lane {}
unsafe impl Sync for Lane {}

impl Lane {
    pub fn new(name: &std::ffi::CStr) -> Lane {
        const USER_INITIATED: u32 = 0x19;
        // SAFETY: the queue is made once and never released.
        Lane(unsafe { dispatch_queue_create(name.as_ptr(), dispatch_queue_attr_make_with_qos_class(null(), USER_INITIATED, 0)) })
    }
    pub fn run(&self, work: impl FnOnce() + Send + 'static) {
        // SAFETY: as above.
        unsafe { dispatch_async_f(self.0, wrap(work), perform) };
    }
}

/// How much memory this program uses, in megabytes.
pub fn memory_mb() -> f64 {
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_info(task: u32, kind: u32, out: *mut u32, count: *mut u32) -> i32;
    }
    const VM_INFO: u32 = 22;
    // The footprint is the 19th pair of numbers.
    let (mut info, mut count) = ([0u32; 40], 40);
    // SAFETY: writes at most `count` numbers.
    unsafe { task_info(mach_task_self_, VM_INFO, info.as_mut_ptr(), &mut count) };
    (u64::from(info[36]) | u64::from(info[37]) << 32) as f64 / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_survive_the_way_through_macos() {
        let text = "Größe 🌸 ok";
        let value = Ref::from_text(text);
        assert_eq!(value.text().as_deref(), Some(text));
        assert_eq!(value.letters().unwrap().len(), text.encode_utf16().count());
        assert_eq!((value.number(), value.rect(), value.range()), (None, None, None));
        assert_eq!(Ref::from_number(41).number(), Some(41));
        assert_eq!(Ref::from_range(&(3..10)).unwrap().range(), Some(3..10));
        let list = Ref::from_list(&[&value, &Ref::from_number(1)]);
        assert_eq!(list.list()[0].text().as_deref(), Some(text));
    }

    #[test]
    fn the_memory_in_use_is_believable() {
        assert!((0.5..500.0).contains(&memory_mb()), "{}", memory_mb());
    }

    #[test]
    fn a_tap_that_is_turned_off_stays_off() {
        unsafe extern "C" {
            fn CGEventTapIsEnabled(tap: Raw) -> bool;
            fn CFRunLoopRunInMode(mode: Raw, seconds: f64, once: u8) -> i32;
            fn CFRunLoopGetCurrent() -> Raw;
            static kCFRunLoopDefaultMode: Raw;
        }
        // Only what a drawing tablet's pen does, so that nothing of the user's is held up.
        const PEN: u32 = 24;
        if !may_see_text() {
            return eprintln!("skipped: macOS lets this program watch no keys");
        }
        let tap = Tap::new(&[PEN], true, |_| false).unwrap();
        // SAFETY: plain calls with a port that is alive.
        unsafe {
            // Tests do not run on the main thread, so this one looks after the port.
            let source = Ref::own(CFMachPortCreateRunLoopSource(null(), tap.port.0, 0)).unwrap();
            CFRunLoopAddSource(CFRunLoopGetCurrent(), source.0, kCFRunLoopCommonModes);
            for on in [false, true, false, false] {
                tap.turn(on);
                (0..10).for_each(|_| _ = CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.02, 0));
                assert_eq!(CGEventTapIsEnabled(tap.port.0), on);
            }
        }
    }
}
