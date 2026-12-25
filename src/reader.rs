//! What is being read right now. One thread owns the voice and the sound
//! output; everyone else sends it orders and looks at a small shared picture.

use crate::player::{Output, Queue};
use crate::settings::Settings;
use crate::speaker::Speaker;
use crate::text::{Gap, Part, split};
use crate::voice::RATE;
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Idle,
    /// Asked to read, but no sound has come out yet.
    Starting,
    Reading,
    Paused,
}

enum Order {
    Wake,
    Prepare(Arc<str>),
    /// The text, when it was asked for, and its turn.
    Read(Arc<str>, Instant, u64),
    Pause,
    Resume,
    Stop(u64),
    Refresh,
    Quit,
}

#[derive(Default)]
struct Picture {
    text: Option<Arc<str>>,
    paused: bool,
    /// The sample at which this reading began.
    start: u64,
    /// The last sample, once everything is written.
    end: Option<u64>,
    marks: VecDeque<(u64, Range<usize>)>,
    delay: u64,
    notice: Option<(String, Instant)>,
    /// Counts captures and stops, so that late results can be recognised.
    request: u64,
    /// Counts reads and stops; an order from an earlier turn is out of date.
    turn: u64,
    first_sound: Option<Duration>,
    asked: Option<Instant>,
    awake: bool,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub status: Status,
    pub text: Option<Arc<str>>,
    /// Letters of the word being heard.
    pub word: Option<Range<usize>>,
    pub level: f32,
    pub notice: Option<String>,
    pub first_sound: Option<Duration>,
    pub awake: bool,
}

#[derive(Clone, Copy)]
pub struct Timing {
    /// How long the output may stay silent before it is opened again.
    pub patience: Duration,
    /// How long the voice stays in memory after a reading.
    pub rest: Duration,
    pub notice: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing { patience: Duration::from_millis(1200), rest: Duration::from_secs(20), notice: Duration::from_secs(6) }
    }
}

pub struct Reader {
    orders: Sender<Order>,
    picture: Arc<Mutex<Picture>>,
    queue: Arc<Queue>,
    settings: Arc<Mutex<Settings>>,
    timing: Timing,
    thread: Option<JoinHandle<()>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

const TOO_LONG: usize = 2_000_000;

impl Reader {
    /// `changed` is called whenever the snapshot is worth looking at again.
    pub fn new(
        speaker: Box<dyn Speaker>,
        output: Box<dyn Output>,
        queue: Arc<Queue>,
        settings: Settings,
        timing: Timing,
        changed: impl Fn() + Send + 'static,
    ) -> Self {
        let (orders, inbox) = channel();
        let picture = Arc::new(Mutex::new(Picture::default()));
        let settings = Arc::new(Mutex::new(settings));
        let mut worker = Worker {
            speaker,
            output,
            queue: queue.clone(),
            picture: picture.clone(),
            settings: settings.clone(),
            timing,
            changed: Box::new(changed),
            session: None,
            turn: 0,
            running: false,
            last_use: Instant::now(),
            alive: (0, Instant::now()),
            retried: false,
            awake: false,
        };
        let thread = std::thread::Builder::new().name("reader".into()).spawn(move || worker.run(&inbox)).ok();
        Reader { orders, picture, queue, settings, timing, thread }
    }

    fn order(&self, order: Order) {
        // The thread only ends when the app does.
        let _ = self.orders.send(order);
    }

    /// Notes that a capture has begun. Its number must come back with the text.
    pub fn begin(&self) -> u64 {
        let mut picture = lock(&self.picture);
        picture.request += 1;
        picture.request
    }

    pub fn is_current(&self, request: u64) -> bool {
        lock(&self.picture).request == request
    }

    /// Loads the voice because a reading is likely.
    pub fn wake(&self) {
        self.order(Order::Wake);
    }

    /// Makes the first sounds of a text without playing them.
    pub fn prepare(&self, text: &str) {
        if lock(&self.picture).text.is_none() && !text.trim().is_empty() && text.len() < TOO_LONG {
            self.order(Order::Prepare(text.into()));
        }
    }

    pub fn read(&self, text: &str) -> Result<(), String> {
        let problem = match () {
            _ if text.trim().is_empty() => Some("There is no text to read here."),
            _ if text.len() > TOO_LONG => Some("This text is too long to read in one go. Select a part of it."),
            _ => None,
        };
        if let Some(problem) = problem {
            self.tell(problem);
            return Err(problem.into());
        }
        let text: Arc<str> = text.into();
        let turn = {
            let mut picture = lock(&self.picture);
            picture.request += 1;
            picture.turn += 1;
            picture.notice = None;
            picture.paused = false;
            picture.text = Some(text.clone());
            picture.start = u64::MAX;
            picture.end = None;
            picture.first_sound = None;
            picture.turn
        };
        self.order(Order::Read(text, Instant::now(), turn));
        Ok(())
    }

    /// One tap of the key on some text: read it, or pause and resume it.
    pub fn tap(&self, text: &str) -> Result<(), String> {
        let same = lock(&self.picture).text.as_deref().is_some_and(|now| now == text || text.trim().is_empty());
        if same {
            self.toggle();
            return Ok(());
        }
        self.read(text)
    }

    pub fn toggle(&self) {
        if lock(&self.picture).paused { self.resume() } else { self.pause() }
    }
    pub fn pause(&self) {
        let mut picture = lock(&self.picture);
        if picture.text.is_some() {
            picture.paused = true;
            self.queue.hold(true);
            self.order(Order::Pause);
        }
    }
    pub fn resume(&self) {
        let mut picture = lock(&self.picture);
        if picture.text.is_some() {
            picture.paused = false;
            self.order(Order::Resume);
        }
    }

    /// Silence at once, and nothing that was still on its way may start.
    pub fn stop(&self) {
        let mut picture = lock(&self.picture);
        picture.request += 1;
        picture.turn += 1;
        picture.text = None;
        picture.notice = None;
        picture.paused = false;
        self.queue.hold(true);
        self.queue.clear();
        self.order(Order::Stop(picture.turn));
    }

    pub fn tell(&self, notice: &str) {
        lock(&self.picture).notice = Some((notice.into(), Instant::now()));
    }

    /// Uses new settings, carrying on from the word being heard.
    pub fn set(&self, settings: Settings) {
        let old = std::mem::replace(&mut *lock(&self.settings), settings.clone());
        let sound = |s: &Settings| (s.speed, s.silence, s.softer, s.own_words.clone());
        if sound(&old) != sound(&settings) && lock(&self.picture).text.is_some() {
            self.order(Order::Refresh);
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut picture = lock(&self.picture);
        if picture.notice.as_ref().is_some_and(|(_, since)| since.elapsed() > self.timing.notice) {
            picture.notice = None;
        }
        let taken = self.queue.taken();
        let moving = taken > picture.start;
        let heard = taken.saturating_sub(picture.delay);
        Snapshot {
            status: match () {
                _ if picture.text.is_none() => Status::Idle,
                _ if picture.paused => Status::Paused,
                _ if moving => Status::Reading,
                _ => Status::Starting,
            },
            text: picture.text.clone(),
            word: moving.then(|| picture.marks.iter().take_while(|(at, _)| *at <= heard).last().map(|m| m.1.clone())).flatten(),
            level: if picture.paused { 0.0 } else { self.queue.level() },
            notice: picture.notice.as_ref().map(|n| n.0.clone()),
            first_sound: picture.first_sound,
            awake: picture.awake,
        }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.order(Order::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Session {
    text: Arc<str>,
    parts: Vec<Part>,
    next: usize,
    /// Words before this letter are skipped, when carrying on in the middle.
    from: usize,
    /// Finished sound that did not fit in the queue yet.
    waiting: VecDeque<f32>,
    said_anything: bool,
    /// Prepared, waiting for the key to come up.
    held: Option<Instant>,
    paused: bool,
    ended: bool,
}

struct Worker {
    speaker: Box<dyn Speaker>,
    output: Box<dyn Output>,
    queue: Arc<Queue>,
    picture: Arc<Mutex<Picture>>,
    settings: Arc<Mutex<Settings>>,
    timing: Timing,
    changed: Box<dyn Fn() + Send>,
    session: Option<Session>,
    /// The turn being read.
    turn: u64,
    running: bool,
    last_use: Instant,
    /// The output's own count of requests, and when it last moved.
    alive: (u64, Instant),
    retried: bool,
    awake: bool,
}

impl Worker {
    fn run(&mut self, inbox: &Receiver<Order>) {
        loop {
            let busy = self.session.is_some() || self.running;
            let wait = match () {
                _ if self.wants_to_speak() => Duration::ZERO,
                _ if busy => Duration::from_millis(15),
                _ if self.awake => self.timing.rest,
                _ => Duration::from_secs(3600),
            };
            match inbox.recv_timeout(wait) {
                Ok(Order::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(order) => {
                    self.last_use = Instant::now();
                    self.obey(order);
                    (self.changed)();
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.speak();
            self.watch();
        }
        self.output.stop();
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Wake => self.wake(),
            Order::Prepare(text) => {
                if self.session.is_none() {
                    self.turn = lock(&self.picture).turn;
                    self.begin(text, 0, Some(Instant::now()));
                }
            }
            Order::Read(_, _, turn) if turn != lock(&self.picture).turn => {}
            Order::Read(text, asked, turn) => {
                self.turn = turn;
                lock(&self.picture).asked = Some(asked);
                self.queue.listen();
                match &mut self.session {
                    Some(session) if session.held.is_some() && session.text == text => {
                        session.held = None;
                        self.publish_start();
                        self.speak();
                        self.queue.hold(false);
                        self.start_output();
                    }
                    _ => self.begin(text, 0, None),
                }
            }
            Order::Pause => {
                if let Some(session) = &mut self.session {
                    session.paused = true;
                    self.queue.hold(true);
                }
            }
            Order::Resume => {
                if let Some(session) = &mut self.session {
                    session.paused = false;
                    self.start_output();
                    self.queue.hold(false);
                }
            }
            Order::Stop(turn) => self.end(turn),
            Order::Refresh => {
                if let Some(old) = self.session.take() {
                    let heard = {
                        let picture = lock(&self.picture);
                        let now = self.queue.taken().saturating_sub(picture.delay);
                        picture.marks.iter().take_while(|(at, _)| *at <= now).last().map(|m| m.1.start)
                    };
                    let paused = old.paused;
                    self.begin(old.text, heard.unwrap_or(old.from), old.held);
                    if let (true, Some(session)) = (paused, &mut self.session) {
                        session.paused = true;
                        self.queue.hold(true);
                    }
                }
            }
            Order::Quit => {}
        }
    }

    fn wake(&mut self) {
        match self.speaker.wake() {
            Ok(()) => self.set_awake(true),
            Err(problem) => self.fail(&problem),
        }
    }
    fn set_awake(&mut self, awake: bool) {
        self.awake = awake;
        lock(&self.picture).awake = awake;
    }

    fn begin(&mut self, text: Arc<str>, from: usize, held: Option<Instant>) {
        self.queue.hold(true);
        self.queue.clear();
        if !self.running {
            self.queue.settle();
        }
        let parts = split(&text);
        let next = parts.iter().rposition(|p| p.start16 <= from).unwrap_or(0);
        self.session = Some(Session {
            text,
            parts,
            next,
            from,
            waiting: VecDeque::new(),
            said_anything: false,
            held,
            paused: false,
            ended: false,
        });
        self.retried = false;
        self.publish_start();
        self.wake();
        self.speak();
        if self.session.is_some() {
            self.start_output();
            self.queue.hold(held.is_some());
        }
    }

    fn publish_start(&self) {
        let mut picture = lock(&self.picture);
        // Prepared sound is already in the queue; its marks stay.
        let start = self.queue.taken();
        picture.marks.retain(|(at, _)| *at >= start);
        picture.start = start;
        picture.end = None;
    }

    fn start_output(&mut self) {
        if self.running {
            return;
        }
        self.queue.settle();
        self.alive = (self.queue.asked(), Instant::now());
        match self.output.start(&self.queue) {
            Ok(()) => {
                self.running = true;
                lock(&self.picture).delay = (self.output.delay() * RATE as f32) as u64;
            }
            // `watch` tries once more before giving up.
            Err(_) => self.output.stop(),
        }
    }
    fn stop_output(&mut self) {
        self.output.stop();
        self.running = false;
        self.queue.settle();
    }

    fn wants_to_speak(&self) -> bool {
        self.session.as_ref().is_some_and(|s| {
            let enough = s.held.is_some() && s.said_anything;
            !s.ended && !enough && s.waiting.len() < RATE && self.queue.room() > 0
        })
    }

    /// Moves one more part of the text into the queue.
    fn speak(&mut self) {
        let wants = self.wants_to_speak();
        let Some(session) = &mut self.session else { return };
        if wants && let Some(part) = session.parts.get(session.next) {
            let settings = lock(&self.settings).clone();
            let spoken = match self.speaker.say(&session.text, part, &settings) {
                Ok(spoken) => spoken,
                Err(problem) => return self.fail(&problem),
            };
            session.next += 1;
            let mut picture = lock(&self.picture);
            for mut piece in spoken {
                let mut cut = 0;
                if session.from > part.start16 {
                    let keep = piece.words.iter().position(|(_, letters)| letters.end > session.from);
                    let Some(keep) = keep else { continue };
                    cut = piece.words[keep].0;
                    piece.words.drain(..keep);
                    piece.samples.drain(..cut);
                    let ramp = (RATE / 200).min(piece.samples.len());
                    piece.samples[..ramp].iter_mut().enumerate().for_each(|(i, v)| *v *= i as f32 / ramp as f32);
                }
                let base = self.queue.written() + session.waiting.len() as u64;
                picture.marks.extend(piece.words.into_iter().map(|(at, letters)| (base + (at - cut) as u64, letters)));
                session.waiting.extend(piece.samples);
                session.said_anything = true;
            }
            let silence = match part.gap {
                Gap::None => 0.0,
                Gap::Short => settings.silence * 0.6,
                Gap::Paragraph => settings.silence,
            };
            if session.said_anything {
                session.waiting.extend(std::iter::repeat_n(0.0, (silence * RATE as f32) as usize));
            }
        }
        while !session.waiting.is_empty() {
            let count = self.queue.write(session.waiting.as_slices().0);
            session.waiting.drain(..count);
            if count == 0 {
                break;
            }
        }
        if session.next >= session.parts.len() && session.waiting.is_empty() && !session.ended {
            session.ended = true;
            if !session.said_anything {
                return self.fail("Heart can only read English, and found none here.");
            }
            lock(&self.picture).end = Some(self.queue.written());
        }
    }

    /// Notices the end, a dead sound output, and long quiet.
    fn watch(&mut self) {
        let asked = self.queue.asked();
        if asked != self.alive.0 {
            self.alive = (asked, Instant::now());
        }
        let Some(session) = &self.session else {
            if self.running && self.last_use.elapsed() > Duration::from_millis(400) {
                self.stop_output();
            }
            if self.awake && !self.running && self.last_use.elapsed() >= self.timing.rest {
                self.speaker.rest();
                self.set_awake(false);
                give_memory_back();
            }
            return;
        };
        if let Some(since) = session.held {
            if since.elapsed() > Duration::from_secs(4) {
                self.end(self.turn);
            }
            return;
        }
        if session.paused {
            if self.running && self.last_use.elapsed() > Duration::from_millis(400) {
                self.stop_output();
            }
            return;
        }
        if let Some(at) = self.queue.heard_at() {
            let mut picture = lock(&self.picture);
            if let Some(asked) = picture.asked.take() {
                picture.first_sound = Some(at.saturating_duration_since(asked));
                drop(picture);
                (self.changed)();
            }
        }
        let taken = self.queue.taken();
        let finished = {
            let mut picture = lock(&self.picture);
            let heard = taken.saturating_sub(picture.delay);
            while picture.marks.get(1).is_some_and(|(at, _)| *at <= heard) {
                picture.marks.pop_front();
            }
            picture.end.is_some_and(|end| heard >= end || taken >= end && picture.delay == 0)
        };
        // Extra silence flows until the last sample has left the speakers.
        if finished {
            self.last_use = Instant::now();
            self.end(self.turn);
            (self.changed)();
        } else if lock(&self.picture).end.is_some_and(|end| taken >= end) {
            let delay = lock(&self.picture).delay;
            lock(&self.picture).delay = delay.saturating_sub(RATE as u64 / 66);
        } else if self.alive.1.elapsed() > if self.running { self.timing.patience } else { self.timing.patience / 4 } {
            if self.retried {
                self.stop_output();
                self.fail("No sound is coming out. Check the sound output in Control Center, then try again.");
            } else {
                self.retried = true;
                self.stop_output();
                self.start_output();
            }
        }
    }

    /// Ends the reading of one turn. A newer reading may already be waiting in
    /// line; what the picture says about that one must stay.
    fn end(&mut self, turn: u64) {
        self.session = None;
        self.queue.hold(true);
        self.queue.clear();
        let mut picture = lock(&self.picture);
        picture.marks.clear();
        picture.end = None;
        picture.asked = None;
        if picture.turn == turn {
            picture.text = None;
            picture.paused = false;
        }
    }

    fn fail(&mut self, problem: &str) {
        self.end(self.turn);
        lock(&self.picture).notice = Some((problem.into(), Instant::now()));
        (self.changed)();
    }
}

fn give_memory_back() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    // SAFETY: a null zone means all zones; the call only returns unused pages.
    unsafe {
        malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}

#[cfg(test)]
mod tests;
