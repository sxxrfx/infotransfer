//! Threads that take turns on one real thread. Whoever waits hands over to
//! another one, and when all of them wait, the time jumps to the next thing
//! that happens. A seed decides every choice, so a run can be repeated.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;

pub type Work = Box<dyn FnOnce()>;

/// What the main thread waits for.
const MAIN: usize = 1;

/// Everybody who does not belong to a pretend program.
pub const TESTER: i32 = 0;

const FOREVER: u64 = u64::MAX;
const STACK: usize = 512 * 1024;
/// A pretend day. Whoever is still waiting then waits for something that never comes.
const TOO_LATE: u64 = START + 86_400 * 1_000_000_000;
/// Not zero, because the core subtracts from the time.
const START: u64 = 3_600 * 1_000_000_000;

core::arch::global_asm!(
    ".globl _sim_switch",
    ".p2align 2",
    "_sim_switch:",
    "sub sp, sp, #160",
    "stp x19, x20, [sp]",
    "stp x21, x22, [sp, #16]",
    "stp x23, x24, [sp, #32]",
    "stp x25, x26, [sp, #48]",
    "stp x27, x28, [sp, #64]",
    "stp x29, x30, [sp, #80]",
    "stp d8, d9, [sp, #96]",
    "stp d10, d11, [sp, #112]",
    "stp d12, d13, [sp, #128]",
    "stp d14, d15, [sp, #144]",
    "mov x9, sp",
    "str x9, [x0]",
    "mov sp, x1",
    "ldp x19, x20, [sp]",
    "ldp x21, x22, [sp, #16]",
    "ldp x23, x24, [sp, #32]",
    "ldp x25, x26, [sp, #48]",
    "ldp x27, x28, [sp, #64]",
    "ldp x29, x30, [sp, #80]",
    "ldp d8, d9, [sp, #96]",
    "ldp d10, d11, [sp, #112]",
    "ldp d12, d13, [sp, #128]",
    "ldp d14, d15, [sp, #144]",
    "add sp, sp, #160",
    "ret",
);
unsafe extern "C" {
    /// Keeps the place in one stack and goes on in another.
    fn sim_switch(old: *mut usize, new: usize);
}

#[derive(PartialEq)]
enum Stage {
    Ready,
    Waiting,
    Free,
}

struct Fiber {
    stage: Stage,
    /// Where it goes on.
    place: usize,
    stack: Vec<u128>,
    work: Option<Work>,
    /// What it waits for, and until when at most.
    key: usize,
    until: u64,
    program: i32,
    /// It has to end; whatever it calls next unwinds it.
    ended: bool,
}

struct Ended;

#[derive(Default)]
struct Turns {
    fibers: Vec<Fiber>,
    current: usize,
    now: u64,
    /// What the main thread does next, and what it does at some time.
    main: VecDeque<Work>,
    later: Vec<(u64, u64, Work)>,
    count: u64,
    stopped: Vec<i32>,
    failure: Option<Box<dyn Any + Send>>,
    /// How often somebody of the app went on after waiting.
    wakes: u64,
}

thread_local! {
    static TURNS: RefCell<Turns> = RefCell::default();
    static CHANCE: Cell<u64> = const { Cell::new(1) };
    /// One in so many calls hands over although it need not. 0 is never.
    static EAGER: Cell<u64> = const { Cell::new(0) };
    /// The world is over and what it left is dropped: nobody waits any more.
    static TIDY: Cell<bool> = const { Cell::new(false) };
}

fn with<T>(work: impl FnOnce(&mut Turns) -> T) -> T {
    TURNS.with_borrow_mut(work)
}

/// A number below `limit`, decided by the seed.
pub fn below(limit: u64) -> u64 {
    CHANCE.with(|chance| {
        let mut n = chance.get();
        n ^= n << 13;
        n ^= n >> 7;
        n ^= n << 17;
        chance.set(n);
        (n >> 11) % limit.max(1)
    })
}

/// Whether nobody interferes, so that everything takes as long as it should.
pub fn is_calm() -> bool {
    EAGER.get() == 0
}

/// Nanoseconds.
pub fn now() -> u64 {
    with(|t| t.now)
}

/// Runs a test in a world of its own. With seed 0 nobody interferes.
pub fn world(seed: u64, eager: u64, test: impl FnOnce(), clean: impl FnOnce()) {
    CHANCE.set(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    (0..4).for_each(|_| _ = below(2));
    EAGER.set(eager);
    let tester = Fiber { stage: Stage::Ready, place: 0, stack: vec![], work: None, key: 0, until: FOREVER, program: TESTER, ended: false };
    with(|t| {
        t.fibers.truncate(1);
        if t.fibers.is_empty() { t.fibers.push(tester) } else { t.fibers[0] = tester }
        (t.current, t.now, t.count, t.wakes) = (0, START, 0, 0);
    });
    let result = catch_unwind(AssertUnwindSafe(test));
    EAGER.set(0);
    with(|t| t.fibers[0].ended = true);
    let result = with(|t| t.failure.take()).map_or(result, Err);
    let all = with(|t| t.fibers.len());
    // From the newest to the oldest, as whoever was started by another one is newer.
    for i in (1..all).rev() {
        let begun = with(|t| {
            let fiber = &mut t.fibers[i];
            fiber.ended = true;
            let begun = fiber.stage != Stage::Free && fiber.work.is_none();
            fiber.stage = if begun { Stage::Ready } else { Stage::Free };
            (begun, fiber.work.take())
        });
        drop(begun.1);
        if begun.0 {
            go(i);
        }
    }
    TIDY.set(true);
    clean();
    let left = with(|t| (std::mem::take(&mut t.later), std::mem::take(&mut t.main), std::mem::take(&mut t.stopped), t.failure.take()));
    drop(left);
    TIDY.set(false);
    if let Err(problem) = result {
        eprintln!("this was seed {seed}. {}", problem.downcast_ref::<&str>().unwrap_or(&""));
        resume_unwind(problem);
    }
}

/// Does all that comes for the main thread, one thing after the other.
pub fn main_thread(mut did: impl FnMut(u64)) {
    while let Some(work) = wait(MAIN, None, || with(|t| t.main.pop_front())) {
        let start = now();
        work();
        did(now() - start);
    }
}

pub fn on_main(work: impl FnOnce() + 'static) {
    with(|t| t.main.push_back(Box::new(work)));
    wake(MAIN);
    pass();
}

pub fn wakes() -> u64 {
    with(|t| t.wakes)
}

/// How many things will come for the main thread.
pub fn waiting_for_main() -> usize {
    with(|t| t.main.len() + t.later.len())
}

pub fn spawn(program: i32, work: impl FnOnce() + 'static) {
    extern "C" fn start() -> ! {
        let work = with(|t| t.fibers[t.current].work.take()).unwrap();
        let result = catch_unwind(AssertUnwindSafe(work));
        let next = with(|t| {
            t.fibers[t.current].stage = Stage::Free;
            if let Err(problem) = result
                && !problem.is::<Ended>()
            {
                t.failure.get_or_insert(problem);
                t.fibers[0].ended = true;
            }
            if t.fibers[0].ended { 0 } else { t.next() }
        });
        go(next);
        unreachable!("a finished thread went on");
    }
    let work = Box::new(work);
    with(|t| {
        let free = t.fibers.iter().skip(1).position(|f| f.stage == Stage::Free).map(|i| i + 1);
        let stack = free.map_or_else(|| Vec::with_capacity(STACK / 16), |i| std::mem::take(&mut t.fibers[i].stack));
        // The frame that `sim_switch` takes its registers from; only the way back matters.
        let top = stack.as_ptr() as usize + STACK - 160;
        // SAFETY: the frame lies inside the stack, which nobody uses.
        unsafe {
            let frame = std::slice::from_raw_parts_mut(top as *mut usize, 20);
            frame.fill(0);
            frame[11] = start as *const () as usize;
        }
        let fiber = Fiber { stage: Stage::Ready, place: top, stack, work: Some(work), key: 0, until: FOREVER, program, ended: false };
        match free {
            Some(i) => t.fibers[i] = fiber,
            None => t.fibers.push(fiber),
        }
    });
    pass();
}

/// Does something on the main thread at a time.
pub fn later(at: u64, work: impl FnOnce() + 'static) {
    with(|t| {
        t.count += 1;
        t.later.push((at, t.count, Box::new(work)));
    });
}

/// The program of the one that calls.
pub fn program() -> i32 {
    with(|t| t.fibers.get(t.current).map_or(TESTER, |f| f.program))
}

/// Ends all threads of a program where they are.
pub fn end(program: i32) {
    with(|t| t.fibers.iter_mut().filter(|f| f.program == program && f.stage != Stage::Free).for_each(|f| (f.ended, f.stage) = (true, Stage::Ready)));
}

/// Lets a program hang, or go on.
pub fn stop(program: i32, on: bool) {
    with(|t| if on { t.stopped.push(program) } else { t.stopped.retain(|p| *p != program) });
}

/// How many threads a program has.
pub fn count(program: i32) -> usize {
    with(|t| t.fibers.iter().filter(|f| f.program == program && f.stage != Stage::Free).count())
}

impl Turns {
    fn next(&mut self) -> usize {
        loop {
            let can_run = |f: &Fiber| f.stage == Stage::Ready && (f.ended || !self.stopped.contains(&f.program));
            let ready = self.fibers.iter().filter(|f| can_run(f)).count();
            if ready > 0 {
                let chosen = below(ready as u64) as usize;
                return self.fibers.iter().enumerate().filter(|(_, f)| can_run(f)).nth(chosen).unwrap().0;
            }
            let sleeper = self.fibers.iter().filter(|f| f.stage == Stage::Waiting).map(|f| f.until).min().unwrap_or(FOREVER);
            let first = self.later.iter().map(|l| (l.0, l.1)).min();
            let at = first.map_or(FOREVER, |f| f.0).min(sleeper);
            if at >= TOO_LATE {
                self.failure.get_or_insert(Box::new("everybody waits for ever"));
                self.fibers[0].ended = true;
                return 0;
            }
            self.now = self.now.max(at);
            if first.is_some_and(|f| f.0 <= sleeper) {
                let i = self.later.iter().position(|l| Some((l.0, l.1)) == first).unwrap();
                let work = self.later.swap_remove(i).2;
                self.main.push_back(work);
                self.fibers.iter_mut().filter(|f| f.stage == Stage::Waiting && f.key == MAIN).for_each(|f| f.stage = Stage::Ready);
            }
            for fiber in self.fibers.iter_mut().filter(|f| f.stage == Stage::Waiting && f.until <= self.now) {
                fiber.stage = Stage::Ready;
            }
        }
    }
}

fn go(next: usize) {
    let places = with(|t| {
        t.wakes += u64::from(t.fibers[next].program != TESTER);
        let old = std::mem::replace(&mut t.current, next);
        (old != next).then(|| (&raw mut t.fibers[old].place, t.fibers[next].place))
    });
    if let Some((old, new)) = places {
        // SAFETY: `new` is where another fiber stopped, or the frame made in
        // `spawn`. Nothing is borrowed, and no fiber leaves this real thread.
        unsafe { sim_switch(old, new) };
    }
}

fn has_ended() -> bool {
    with(|t| t.fibers.get(t.current).is_none_or(|f| f.ended))
}

/// Ends the caller if its program has ended. Inside a destructor nothing more can be done.
fn check() {
    if has_ended() && !TIDY.get() && !std::thread::panicking() {
        resume_unwind(Box::new(Ended));
    }
}

/// Ends the program of the caller.
pub fn leave() -> ! {
    end(program());
    resume_unwind(Box::new(Ended))
}

/// Waits until there is something, or until a time. Nothing also when the
/// caller has ended and only tidies up.
pub fn wait<T>(key: usize, until: Option<u64>, mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    loop {
        if let Some(value) = ready() {
            return Some(value);
        }
        check();
        let until = until.unwrap_or(FOREVER);
        if has_ended() || now() >= until {
            return None;
        }
        let next = with(|t| {
            let i = t.current;
            (t.fibers[i].stage, t.fibers[i].key, t.fibers[i].until) = (Stage::Waiting, key, until);
            t.next()
        });
        go(next);
    }
}

pub fn wake(key: usize) {
    with(|t| t.fibers.iter_mut().filter(|f| f.stage == Stage::Waiting && f.key == key).for_each(|f| f.stage = Stage::Ready));
}

pub fn sleep(nanoseconds: u64) {
    let until = now() + nanoseconds;
    wait(0, Some(until), || None::<()>);
    check();
}

/// A place where another thread may come first.
pub fn pass() {
    let eager = EAGER.get();
    if eager != 0 && below(eager) == 0 && !std::thread::panicking() {
        // Now and then macOS leaves a thread waiting for a moment.
        if below(16) == 0 {
            return sleep(below(3_000_000));
        }
        let next = with(|t| t.next());
        go(next);
        check();
    }
}

pub fn key<T: ?Sized>(of: &T) -> usize {
    (&raw const *of).cast::<()>() as usize
}

/// Something that only fibers of one real thread touch.
pub struct Here<T>(pub RefCell<T>);

// SAFETY: a world and everything in it stays on one real thread. The core
// wants these because its real threads need them.
unsafe impl<T> Send for Here<T> {}
unsafe impl<T> Sync for Here<T> {}

pub type Shared<T> = Arc<Here<T>>;

pub fn shared<T>(value: T) -> Shared<T> {
    Arc::new(Here(RefCell::new(value)))
}
