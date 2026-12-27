//! The pretend side of `crate::mac`. Whatever is not here is the real thing.

use super::{APP, fibers, mac};
use std::collections::VecDeque;
use std::ffi::CStr;

#[path = "../mac.rs"]
#[allow(dead_code, reason = "the pretend ones hide some")]
mod real;
pub use super::apps::{Ref, windows};
pub use real::*;

pub fn may_see_text() -> bool {
    fibers::sleep(1_000_000);
    mac(|m| m.may_see_text)
}
pub fn may_see_screen() -> bool {
    fibers::sleep(8_000_000);
    mac(|m| m.may_see_screen)
}
pub fn ask_to_see_text() {
    mac(|m| m.opened.push("ask for text".into()));
}
pub fn ask_to_see_screen() {
    mac(|m| m.opened.push("ask for the screen".into()));
}
pub fn meet_the_screen() {}
pub fn set_patience(_: f32) {}
pub fn late() -> u32 {
    mac(|m| m.late)
}
pub fn sign_in() {}
pub fn pointer() -> Point {
    mac(|m| m.pointer)
}
pub fn front_app() -> i32 {
    mac(|m| m.apps.first().map_or(0, |app| app.id))
}
pub fn memory_mb() -> f64 {
    1.0
}
pub fn now() -> u64 {
    fibers::now()
}
pub fn end(app: i32) {
    fibers::end(app);
}

pub fn keystroke(kind: u32, code: i64, flags: u64) -> Option<Event> {
    Some(Event { kind, code, flags, repeats: false, place: pointer(), at: now() })
}

pub struct Watcher {
    number: u64,
    pub kinds: Vec<u32>,
    pub takes: bool,
    pub is_on: bool,
    pub call: fn(Event) -> bool,
}

pub struct Tap(u64);

impl Tap {
    pub fn new(kinds: &[u32], takes: bool, call: fn(Event) -> bool) -> Option<Tap> {
        mac(|m| {
            m.count += 1;
            let watcher = Watcher { number: m.count, kinds: kinds.to_vec(), takes, is_on: true, call };
            m.may_see_text.then(|| {
                m.watchers.push(watcher);
                Tap(m.count)
            })
        })
    }
    pub fn turn(&self, on: bool) {
        mac(|m| m.watchers.iter_mut().filter(|w| w.number == self.0).for_each(|w| w.is_on = on));
    }
}
impl Drop for Tap {
    fn drop(&mut self) {
        mac(|m| m.watchers.retain(|w| w.number != self.0));
    }
}

pub fn answer_wishes(call: fn(Wish)) {
    mac(|m| m.wished = Some(call));
}
pub fn when_announced(name: &str, call: fn()) {
    mac(|m| m.announced.push((name.into(), call)));
}

pub fn run() {
    fibers::main_thread(|took| mac(|m| m.longest = m.longest.max(took)));
}
pub fn on_main(work: impl FnOnce() + 'static) {
    fibers::on_main(work);
}
pub fn after(seconds: f64, work: impl FnOnce() + 'static) {
    fibers::later(now() + (seconds * 1e9) as u64, work);
}

/// Every world has its own queue for each name.
pub struct Lane(&'static CStr);

impl Lane {
    pub fn new(name: &'static CStr) -> Lane {
        Lane(name)
    }
    pub fn run(&self, work: impl FnOnce() + 'static) {
        let known = mac(|m| m.lanes.get(self.0).cloned());
        let lane = known.unwrap_or_else(|| {
            let lane = fibers::shared(VecDeque::<fibers::Work>::new());
            mac(|m| m.lanes.insert(self.0, lane.clone()));
            let works = lane.clone();
            fibers::spawn(APP, move || {
                while let Some(work) = fibers::wait(fibers::key(&*works), None, || works.0.borrow_mut().pop_front()) {
                    work();
                }
            });
            lane
        });
        lane.0.borrow_mut().push_back(Box::new(work));
        fibers::wake(fibers::key(&*lane));
        fibers::pass();
    }
}
