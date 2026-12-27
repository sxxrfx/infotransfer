//! The pretend side of `crate::world`: the same names as in `std`.

use super::fibers::{self, Here, key, shared, wait, wake};
use std::ops::{Add, Deref, DerefMut, Sub};
use std::sync::PoisonError;
use std::sync::atomic::Ordering;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instant(u64);

impl Instant {
    pub fn now() -> Self {
        Instant(fibers::now())
    }
    pub fn elapsed(&self) -> Duration {
        Instant::now().saturating_duration_since(*self)
    }
    pub fn saturating_duration_since(&self, earlier: Self) -> Duration {
        Duration::from_nanos(self.0.saturating_sub(earlier.0))
    }
}
impl Add<Duration> for Instant {
    type Output = Instant;
    fn add(self, more: Duration) -> Self {
        Instant(self.0 + more.as_nanos() as u64)
    }
}
impl Sub<Duration> for Instant {
    type Output = Instant;
    fn sub(self, less: Duration) -> Self {
        Instant(self.0 - less.as_nanos() as u64)
    }
}

pub fn var_os(name: &str) -> Option<std::ffi::OsString> {
    super::mac(|m| m.env.get(name).map(Into::into))
}

macro_rules! atomics {
    ($($name:ident $kind:ty),*) => {$(
        /// Another thread may come before every use.
        pub struct $name(std::sync::atomic::$name);
        #[allow(dead_code, reason = "every kind has the same ones")]
        impl $name {
            pub const fn new(value: $kind) -> Self {
                $name(std::sync::atomic::$name::new(value))
            }
            pub fn load(&self, order: Ordering) -> $kind {
                fibers::pass();
                self.0.load(order)
            }
            pub fn store(&self, value: $kind, order: Ordering) {
                fibers::pass();
                self.0.store(value, order);
            }
        }
    )*};
}
atomics!(AtomicBool bool, AtomicU64 u64, AtomicUsize usize);

impl AtomicU64 {
    pub fn fetch_add(&self, more: u64, order: Ordering) -> u64 {
        self.0.fetch_add(more, order)
    }
}

/// A static one: every world has its own.
pub struct Flag(bool);

impl Flag {
    pub const fn new(value: bool) -> Self {
        Flag(value)
    }
    pub fn load(&self, _: Ordering) -> bool {
        fibers::pass();
        super::mac(|m| *m.flags.get(&key(self)).unwrap_or(&self.0))
    }
    pub fn store(&self, value: bool, order: Ordering) {
        self.swap(value, order);
    }
    pub fn swap(&self, value: bool, _: Ordering) -> bool {
        fibers::pass();
        super::mac(|m| m.flags.insert(key(self), value).unwrap_or(self.0))
    }
}

/// The same for a value that is made once.
pub struct Once<T>(std::marker::PhantomData<fn() -> T>, #[allow(dead_code, reason = "so that each has a place of its own")] u8);

impl<T: Clone + 'static> Once<T> {
    pub const fn new() -> Self {
        Once(std::marker::PhantomData, 0)
    }
    pub fn get(&self) -> Option<T> {
        super::mac(|m| m.once.get(&key(self)).and_then(|value| value.downcast_ref::<T>().cloned()))
    }
    pub fn get_or_init(&self, make: impl FnOnce() -> T) -> T {
        self.get().unwrap_or_else(|| {
            let value = make();
            super::mac(|m| m.once.insert(key(self), Box::new(value.clone())));
            value
        })
    }
}

pub struct Mutex<T> {
    locked: Here<bool>,
    value: Here<T>,
}

pub struct MutexGuard<'a, T> {
    lock: &'a Mutex<T>,
    value: std::cell::RefMut<'a, T>,
}

type Locked<G> = Result<G, PoisonError<G>>;

impl<T> Mutex<T> {
    pub const fn new(value: T) -> Self {
        Mutex { locked: Here(std::cell::RefCell::new(false)), value: Here(std::cell::RefCell::new(value)) }
    }
    pub fn lock(&self) -> Locked<MutexGuard<'_, T>> {
        fibers::pass();
        wait(key(self), None, || (!self.locked.0.replace(true)).then_some(()));
        Ok(MutexGuard { lock: self, value: self.value.0.borrow_mut() })
    }
}
impl<T: Default> Default for Mutex<T> {
    fn default() -> Self {
        Mutex::new(T::default())
    }
}
impl<T> Drop for MutexGuard<'_, T> {
    fn drop(&mut self) {
        self.lock.locked.0.replace(false);
        wake(key(self.lock));
    }
}
impl<T> Deref for MutexGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}
impl<T> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

pub mod mpsc {
    use super::*;
    use crate::sim::fibers::Shared;
    use std::collections::VecDeque;
    pub use std::sync::mpsc::{RecvError, RecvTimeoutError, SendError, TryRecvError, TrySendError};

    struct Line<T> {
        waiting: VecDeque<T>,
        senders: usize,
        is_heard: bool,
        room: usize,
    }
    pub struct Sender<T>(Shared<Line<T>>);
    pub struct SyncSender<T>(Sender<T>);
    pub struct Receiver<T>(Shared<Line<T>>);

    pub fn sync_channel<T>(room: usize) -> (SyncSender<T>, Receiver<T>) {
        let line = shared(Line { waiting: VecDeque::new(), senders: 1, is_heard: true, room });
        (SyncSender(Sender(line.clone())), Receiver(line))
    }
    pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
        let (sender, receiver) = sync_channel(usize::MAX);
        (sender.0, receiver)
    }

    impl<T> Sender<T> {
        pub fn send(&self, value: T) -> Result<(), SendError<T>> {
            fibers::pass();
            if !self.0.0.borrow().is_heard {
                return Err(SendError(value));
            }
            self.0.0.borrow_mut().waiting.push_back(value);
            wake(key(&*self.0));
            Ok(())
        }
    }
    impl<T> Drop for Sender<T> {
        fn drop(&mut self) {
            self.0.0.borrow_mut().senders -= 1;
            wake(key(&*self.0));
        }
    }
    impl<T> SyncSender<T> {
        pub fn try_send(&self, value: T) -> Result<(), TrySendError<T>> {
            let line = self.0.0.0.borrow();
            let is_full = line.waiting.len() >= line.room;
            drop(line);
            if is_full {
                return Err(TrySendError::Full(value));
            }
            self.0.send(value).map_err(|SendError(value)| TrySendError::Disconnected(value))
        }
    }
    impl<T> Receiver<T> {
        fn next(&self) -> Option<Result<T, RecvError>> {
            let mut line = self.0.0.borrow_mut();
            line.waiting.pop_front().map(Ok).or((line.senders == 0).then_some(Err(RecvError)))
        }
        pub fn recv(&self) -> Result<T, RecvError> {
            fibers::pass();
            wait(key(&*self.0), None, || self.next()).unwrap_or(Err(RecvError))
        }
        pub fn recv_timeout(&self, patience: Duration) -> Result<T, RecvTimeoutError> {
            fibers::pass();
            let until = fibers::now() + patience.as_nanos() as u64;
            let heard = wait(key(&*self.0), Some(until), || self.next()).ok_or(RecvTimeoutError::Timeout)?;
            heard.map_err(|_| RecvTimeoutError::Disconnected)
        }
        pub fn try_recv(&self) -> Result<T, TryRecvError> {
            fibers::pass();
            self.next().ok_or(TryRecvError::Empty)?.map_err(|_| TryRecvError::Disconnected)
        }
    }
    impl<T> Drop for Receiver<T> {
        fn drop(&mut self) {
            let left = {
                let mut line = self.0.0.borrow_mut();
                line.is_heard = false;
                std::mem::take(&mut line.waiting)
            };
            drop(left);
        }
    }
}

pub mod thread {
    use super::*;
    use crate::sim::fibers::Shared;

    pub struct JoinHandle<T>(Shared<(bool, Option<T>)>);

    impl<T> JoinHandle<T> {
        pub fn is_finished(&self) -> bool {
            self.0.0.borrow().0
        }
        pub fn join(self) -> std::thread::Result<T> {
            let done = wait(key(&*self.0), None, || self.0.0.borrow().0.then_some(()));
            done.and_then(|()| self.0.0.borrow_mut().1.take()).ok_or(Box::new("the thread has ended"))
        }
    }

    pub fn spawn<T: 'static>(work: impl FnOnce() -> T + 'static) -> JoinHandle<T> {
        let done = shared((false, None));
        let result = done.clone();
        fibers::spawn(fibers::program(), move || {
            let value = work();
            *result.0.borrow_mut() = (true, Some(value));
            wake(key(&*result));
        });
        JoinHandle(done)
    }

    #[derive(Default)]
    pub struct Builder;

    impl Builder {
        pub fn new() -> Self {
            Builder
        }
        pub fn name(self, _: String) -> Self {
            self
        }
        pub fn spawn<T: 'static>(self, work: impl FnOnce() -> T + 'static) -> std::io::Result<JoinHandle<T>> {
            Ok(spawn(work))
        }
    }

    pub fn sleep(time: Duration) {
        fibers::sleep(time.as_nanos() as u64);
    }
}

pub use super::disk as fs;
pub use super::programs as process;
