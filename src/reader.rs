//! What is being read right now. One thread owns the voice and the sound
//! output; everyone else sends it orders and looks at a small shared picture.

use crate::page::{Passage, byte_at};
use crate::player::{First, Output, Queue};
use crate::settings::Settings;
use crate::speaker::Speaker;
use crate::text::{Gap, Part, length16};
use crate::voice::{RATE, hurry};
use crate::world::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use crate::world::thread::{self, JoinHandle};
use crate::world::{Instant, Mutex, MutexGuard};
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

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
    Warm,
    Wake,
    Prepare(Passage, usize),
    /// What to read, from which UTF-16 unit on, when it was asked for, and its turn.
    Read(Passage, usize, Instant, u64),
    /// More of the same, without stopping. For every UTF-16 unit of the old
    /// text its place in the new one, when that is another text. A reading that
    /// has just ended goes on from the given unit, if there is one.
    Grow(Passage, Option<Arc<Vec<usize>>>, Option<usize>, u64),
    Pause,
    Resume,
    Stop(u64),
    Refresh,
    Quit,
}

#[derive(Default)]
struct Picture {
    passage: Option<Passage>,
    /// Where the word heard last starts, also after the end, and in which text.
    at: usize,
    page: Option<Arc<str>>,
    paused: bool,
    /// The sample at which this reading began.
    start: u64,
    marks: VecDeque<(u64, Range<usize>)>,
    /// The first words of this reading, and for how many samples each is heard.
    said: Vec<(Range<usize>, usize)>,
    delay: u64,
    notice: Option<(String, Instant)>,
    /// Counts captures and stops, so that late results can be recognised.
    request: u64,
    /// Counts reads and stops; an order from an earlier turn is out of date.
    turn: u64,
    first_sound: Option<FirstSound>,
    asked: Option<Instant>,
    awake: bool,
}

impl Picture {
    /// The word that is heard when this many samples have been taken.
    fn heard(&self, taken: u64) -> Option<Range<usize>> {
        let now = taken.saturating_sub(self.delay);
        self.marks.iter().take_while(|(at, _)| *at <= now).last().map(|m| m.1.clone())
    }
}

/// The time from the wish to read until the first sound.
#[derive(Clone, Copy, Debug)]
pub struct FirstSound {
    /// Until it left the speakers.
    pub heard: Duration,
    /// Until this app had handed it to the Mac.
    pub ours: Duration,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub status: Status,
    pub passage: Option<Passage>,
    /// Letters of the word being heard, in UTF-16 units of the whole text.
    pub word: Option<Range<usize>>,
    /// Where the word heard last starts, also after the end, and in which text.
    pub at: usize,
    pub page: Option<Arc<str>>,
    pub level: f32,
    pub notice: Option<String>,
    pub first_sound: Option<FirstSound>,
    pub awake: bool,
}

#[derive(Clone, Copy)]
pub struct Timing {
    /// How long the output may take to start; headphones without a wire need seconds.
    pub start: Duration,
    /// How long the output may stay silent before it is opened again.
    pub patience: Duration,
    /// How long the voice stays in memory after a reading.
    pub rest: Duration,
    pub notice: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing { start: Duration::from_secs(5), patience: Duration::from_millis(1200), rest: Duration::from_secs(20), notice: Duration::from_secs(6) }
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

/// How many words of a reading keep their length.
const SAID: usize = 40;

/// The longest text, in bytes. That is more than a day of listening.
pub const TOO_LONG: usize = 2_000_000;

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
            output: Some(output),
            late: None,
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
        let thread = thread::Builder::new().name("reader".into()).spawn(move || worker.run(&inbox)).ok();
        Reader { orders, picture, queue, settings, timing, thread }
    }

    /// What changes the picture sends its order before it lets go of the lock,
    /// so that orders arrive in the order of the changes.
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

    /// Counts readings and stops.
    pub fn turn(&self) -> u64 {
        lock(&self.picture).turn
    }

    pub fn is_current(&self, request: u64) -> bool {
        lock(&self.picture).request == request
    }

    /// Does what would make the first reading late, once the app has started.
    pub fn warm(&self) {
        self.order(Order::Warm);
    }

    /// Loads the voice because a reading is likely.
    pub fn wake(&self) {
        self.order(Order::Wake);
    }

    /// Makes the first sounds without playing them.
    pub fn prepare(&self, passage: Passage, from: usize) {
        let size = passage.as_str().trim().len();
        if lock(&self.picture).passage.is_none() && (1..TOO_LONG).contains(&size) {
            self.order(Order::Prepare(passage, from));
        }
    }

    /// Reads a passage, from one of its UTF-16 units on, and gives its turn.
    pub fn read(&self, passage: Passage, from: usize) -> Result<u64, String> {
        self.read_since(Instant::now(), passage, from, None)
    }

    /// The same, for a wish that is already a moment old. If it belongs to a
    /// turn, nothing may have been stopped or started since.
    pub fn read_since(&self, asked: Instant, passage: Passage, from: usize, of: Option<u64>) -> Result<u64, String> {
        let problem = match passage.as_str() {
            text if text.trim().is_empty() => Some("There is no text to read here."),
            text if text.len() > TOO_LONG => Some("This text is too long to read in one go. Select a part of it."),
            _ => None,
        };
        if let Some(problem) = problem {
            self.tell(problem);
            return Err(problem.into());
        }
        let mut picture = lock(&self.picture);
        if of.is_some_and(|turn| turn != picture.turn) {
            return Err("it was stopped meanwhile".into());
        }
        picture.request += 1;
        picture.turn += 1;
        picture.notice = None;
        picture.paused = false;
        picture.passage = Some(passage.clone());
        (picture.at, picture.page) = (from, Some(passage.text.clone()));
        picture.start = u64::MAX;
        picture.first_sound = None;
        self.order(Order::Read(passage, from, asked, picture.turn));
        Ok(picture.turn)
    }

    /// Reads on to the end of a longer passage that holds this one. `places`
    /// is needed when the longer one belongs to another text. `from` is where
    /// to go on if the reading has ended meanwhile.
    pub fn grow(&self, passage: Passage, places: Option<Arc<Vec<usize>>>, from: Option<usize>, turn: u64) {
        self.order(Order::Grow(passage, places, from, turn));
    }

    /// Whether something is read, or about to be, and not paused.
    pub fn is_going(&self) -> bool {
        let picture = lock(&self.picture);
        picture.passage.is_some() && !picture.paused
    }

    pub fn toggle(&self) {
        if lock(&self.picture).paused { self.resume() } else { self.pause() }
    }
    pub fn pause(&self) {
        let mut picture = lock(&self.picture);
        if picture.passage.is_some() {
            picture.paused = true;
            self.queue.hold(true);
            self.order(Order::Pause);
        }
    }
    pub fn resume(&self) {
        let mut picture = lock(&self.picture);
        if picture.passage.is_some() {
            picture.paused = false;
            self.order(Order::Resume);
        }
    }

    /// Silence at once, and nothing that was still on its way may start.
    pub fn stop(&self) {
        let mut picture = lock(&self.picture);
        picture.request += 1;
        picture.turn += 1;
        (picture.passage, picture.page) = (None, None);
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
        if sound(&old) != sound(&settings) && lock(&self.picture).passage.is_some() {
            self.order(Order::Refresh);
        }
    }

    /// The first words of the last reading, by their letters in its page, and how long each was heard.
    pub fn said(&self) -> Vec<(Range<usize>, Duration)> {
        let length = |samples: usize| Duration::from_secs_f64(samples as f64 / RATE as f64);
        lock(&self.picture).said.iter().map(|(letters, samples)| (letters.clone(), length(*samples))).collect()
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut picture = lock(&self.picture);
        if picture.notice.as_ref().is_some_and(|(_, since)| since.elapsed() > self.timing.notice) {
            picture.notice = None;
        }
        let taken = self.queue.taken();
        let moving = taken > picture.start;
        let word = if moving { picture.heard(taken) } else { None };
        Snapshot {
            status: match () {
                _ if picture.passage.is_none() => Status::Idle,
                _ if picture.paused => Status::Paused,
                _ if moving => Status::Reading,
                _ => Status::Starting,
            },
            passage: picture.passage.clone(),
            at: word.as_ref().map_or(picture.at, |w| w.start),
            page: picture.page.clone(),
            word,
            level: if picture.paused { 0.0 } else { self.queue.level() },
            notice: picture.notice.as_ref().map(|n| n.0.clone()),
            first_sound: picture.first_sound,
            awake: picture.awake,
        }
    }

    /// Ends the sound before the app ends, because macOS can keep the sound output of an ended program running.
    /// An output that hangs is waited for one second.
    pub fn close(&self) {
        self.order(Order::Quit);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) && self.thread.as_ref().is_some_and(|thread| !thread.is_finished()) {
            thread::sleep(Duration::from_millis(2));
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
    passage: Passage,
    parts: Vec<Part>,
    next: usize,
    /// Words before this letter are skipped, when carrying on in the middle.
    from: usize,
    /// Finished sound that did not fit in the queue yet.
    waiting: VecDeque<f32>,
    said_anything: bool,
    /// How many samples of silence there are since the last word.
    quiet: usize,
    /// Prepared, waiting for the key to come up.
    held: Option<Instant>,
    paused: bool,
    /// The last sample, once everything is written.
    end: Option<u64>,
}

type Started = (Box<dyn Output>, Result<(), String>);

struct Worker {
    speaker: Box<dyn Speaker>,
    /// Only missing while it is being started.
    output: Option<Box<dyn Output>>,
    /// Where an output comes back that took too long to start.
    late: Option<Receiver<Started>>,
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
        hurry();
        loop {
            let busy = self.running || self.session.as_ref().is_some_and(|s| !s.paused);
            let wait = match () {
                _ if self.wants_to_speak() => Duration::ZERO,
                _ if busy => Duration::from_millis(15),
                _ if self.late.is_some() => Duration::from_secs(1),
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
        self.stop_output();
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Warm => self.output.iter_mut().for_each(|output| output.warm()),
            Order::Wake => self.wake(),
            Order::Prepare(passage, from) => {
                let picture = lock(&self.picture);
                let is_quiet = self.session.is_none() && picture.passage.is_none();
                self.turn = if is_quiet { picture.turn } else { self.turn };
                drop(picture);
                if is_quiet {
                    self.begin(passage, from, Some(Instant::now()));
                }
            }
            Order::Read(.., turn) | Order::Grow(.., turn) if turn != lock(&self.picture).turn => {}
            Order::Grow(passage, places, from, turn) => {
                self.grow(passage.clone(), places);
                if self.session.is_some() {
                    return;
                }
                let Some(from) = from else { return };
                let mut picture = lock(&self.picture);
                if picture.turn != turn {
                    return;
                }
                (picture.passage, picture.at) = (Some(passage.clone()), from);
                drop(picture);
                self.turn = turn;
                self.begin(passage, from, None);
            }
            Order::Read(passage, from, asked, turn) => {
                self.turn = turn;
                lock(&self.picture).asked = Some(asked);
                self.queue.listen();
                match &mut self.session {
                    Some(session) if session.held.is_some() && session.passage == passage && session.from == from => {
                        session.held = None;
                        self.publish_start();
                        self.speak();
                        self.let_out();
                        self.start_output(|_| {});
                    }
                    _ => self.begin(passage, from, None),
                }
            }
            // What is only prepared waits for the key; these were meant for a reading before it.
            Order::Pause | Order::Resume if self.session.as_ref().is_some_and(|s| s.held.is_some()) => {}
            Order::Pause => {
                if let Some(session) = &mut self.session {
                    session.paused = true;
                    self.queue.hold(true);
                }
            }
            Order::Resume => {
                if let Some(session) = &mut self.session {
                    session.paused = false;
                    self.start_output(|_| {});
                    self.let_out();
                    // After a long pause the voice loads while the sound made before is heard.
                    if !self.awake {
                        self.wake();
                    }
                }
            }
            Order::Stop(turn) => self.end(turn),
            Order::Refresh => {
                if let Some(old) = self.session.take() {
                    let heard = lock(&self.picture).heard(self.queue.taken()).map(|word| word.start);
                    let paused = old.paused;
                    self.begin(old.passage, heard.unwrap_or(old.from), old.held);
                    if let (true, Some(session)) = (paused, &mut self.session) {
                        session.paused = true;
                        self.queue.hold(true);
                    }
                }
            }
            Order::Quit => {}
        }
    }

    /// Lets the sound out, unless the user stopped or paused it meanwhile. Both
    /// hold it under the same lock, so nothing slips through in between.
    fn let_out(&self) {
        let picture = lock(&self.picture);
        self.queue.hold(picture.paused || picture.turn != self.turn);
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

    fn begin(&mut self, passage: Passage, from: usize, held: Option<Instant>) {
        self.queue.hold(true);
        self.queue.clear();
        if !self.running {
            self.queue.settle();
        }
        lock(&self.picture).said.clear();
        let parts = passage.parts(0);
        let next = parts.iter().rposition(|p| p.start16 <= from).unwrap_or(0);
        self.session = Some(Session {
            passage,
            parts,
            next,
            from,
            waiting: VecDeque::new(),
            said_anything: false,
            quiet: 0,
            held,
            paused: false,
            end: None,
        });
        self.retried = false;
        self.publish_start();
        // Waking the Mac's sound output takes about 90 ms; the first sentence is made meanwhile.
        self.start_output(|this| {
            this.wake();
            this.speak();
        });
        if self.session.is_some() && held.is_none() {
            self.let_out();
        }
    }

    /// Goes on to the end of a longer passage. What is already in the queue stays.
    fn grow(&mut self, passage: Passage, places: Option<Arc<Vec<usize>>>) {
        let start = |at: usize| places.as_ref().map_or(at, |p| p.get(at).or(p.last()).copied().unwrap_or(at));
        let end = |at: usize| if at == 0 { start(0) } else { start(at - 1) + 1 };
        let settings = lock(&self.settings).clone();
        let mut picture = lock(&self.picture);
        (picture.at, picture.page) = (start(picture.at), Some(passage.text.clone()));
        let Some(session) = &mut self.session else { return };
        let Picture { marks, said, .. } = &mut *picture;
        for letters in marks.iter_mut().map(|m| &mut m.1).chain(said.iter_mut().map(|s| &mut s.0)) {
            *letters = start(letters.start)..end(letters.end);
        }
        picture.passage = Some(passage.clone());

        let last = session.next.checked_sub(1).and_then(|i| session.parts.get(i));
        let said = last.map_or(start(session.from), |p| end(p.start16 + length16(&session.passage.text[p.range.clone()])));
        let from = byte_at(&passage.text, said);
        // The old passage may have ended where the longer one has a silence.
        if last.is_some_and(|p| p.gap == Gap::None)
            && let Some(before) = passage.parts(0).iter().find(|p| p.range.end == from)
        {
            session.quiet = silence(before.gap, &settings);
            session.waiting.extend(std::iter::repeat_n(0.0, session.quiet));
        }
        session.parts = passage.parts(from);
        (session.next, session.from, session.end, session.passage) = (0, said, None, passage);
    }

    fn publish_start(&self) {
        let mut picture = lock(&self.picture);
        // Prepared sound is already in the queue; its marks stay.
        let start = self.queue.taken();
        picture.marks.retain(|(at, _)| *at >= start);
        picture.start = start;
    }

    /// Starts the output, and does something else while it starts. The Mac's
    /// sound system can hang; then this gives up, and `watch` says so.
    fn start_output(&mut self, meanwhile: impl FnOnce(&mut Self)) {
        self.take_back();
        let Some(mut output) = self.output.take_if(|_| !self.running) else { return meanwhile(self) };
        self.queue.settle();
        self.alive = (self.queue.asked(), Instant::now());
        let queue = self.queue.clone();
        let (done, started) = channel();
        thread::spawn(move || {
            hurry();
            let result = output.start(&queue);
            if result.is_err() {
                output.stop();
            }
            let _ = done.send((output, result));
        });
        meanwhile(self);
        let Ok((output, result)) = started.recv_timeout(self.timing.start) else {
            self.late = Some(started);
            return;
        };
        // After an error `watch` tries once more before giving up.
        if result.is_ok() {
            self.running = true;
            lock(&self.picture).delay = (output.delay().as_secs_f64() * RATE as f64) as u64;
        }
        self.output = Some(output);
    }

    /// Stops an output that started too late, and keeps it for the next reading.
    fn take_back(&mut self) {
        if let Some(Ok((mut output, _))) = self.late.as_ref().map(Receiver::try_recv) {
            output.stop();
            (self.output, self.late) = (Some(output), None);
        }
    }

    fn stop_output(&mut self) {
        if let Some(output) = &mut self.output {
            output.stop();
        }
        self.running = false;
        self.queue.settle();
    }

    fn wants_to_speak(&self) -> bool {
        self.session.as_ref().is_some_and(|s| {
            let enough = s.held.is_some() && s.said_anything || s.paused && !self.awake;
            s.end.is_none() && !enough && s.waiting.len() < RATE && self.queue.room() > 0
        })
    }

    /// Moves one more part of the text into the queue.
    fn speak(&mut self) {
        let wants = self.wants_to_speak();
        let Some(session) = &mut self.session else { return };
        if wants && let Some(part) = session.parts.get(session.next) {
            let settings = lock(&self.settings).clone();
            let spoken = match self.speaker.say(&session.passage.text, part, &settings.way()) {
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
                    cut = piece.words[keep].0.start;
                    piece.words.drain(..keep);
                    piece.samples.drain(..cut);
                    let ramp = (RATE / 200).min(piece.samples.len());
                    piece.samples[..ramp].iter_mut().enumerate().for_each(|(i, v)| *v *= i as f32 / ramp as f32);
                }
                let base = self.queue.written() + session.waiting.len() as u64;
                let room = SAID.saturating_sub(picture.said.len());
                picture.said.extend(piece.words.iter().take(room).map(|(at, letters)| (letters.clone(), at.len())));
                picture.marks.extend(piece.words.into_iter().map(|(at, letters)| (base + (at.start - cut) as u64, letters)));
                session.waiting.extend(piece.samples);
                (session.said_anything, session.quiet) = (true, 0);
            }
            if session.said_anything {
                // Of several paragraphs without a word in them, only one makes a pause.
                let pause = silence(part.gap, &settings);
                session.waiting.extend(std::iter::repeat_n(0.0, pause.saturating_sub(session.quiet)));
                session.quiet = session.quiet.max(pause);
            }
        }
        while !session.waiting.is_empty() {
            let count = self.queue.write(session.waiting.as_slices().0);
            session.waiting.drain(..count);
            if count == 0 {
                break;
            }
        }
        if session.next >= session.parts.len() && session.waiting.is_empty() && session.end.is_none() {
            if !session.said_anything {
                return self.fail("Heart can only read English, and found none here.");
            }
            session.end = Some(self.queue.written());
        }
    }

    /// Notices the end, a dead sound output, and long quiet.
    fn watch(&mut self) {
        self.take_back();
        let asked = self.queue.asked();
        if asked != self.alive.0 {
            self.alive = (asked, Instant::now());
            self.retried = false;
        }
        let Some(session) = &self.session else {
            if self.rest() {
                self.queue.empty();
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
            self.rest();
            return;
        }
        let end = session.end;
        if let Some(First { at, ahead }) = self.queue.first() {
            let mut picture = lock(&self.picture);
            if let Some(asked) = picture.asked.take() {
                let ours = at.saturating_duration_since(asked);
                // The words light up when they are heard, not when they are taken.
                let later = ahead + self.output.as_ref().map_or(Duration::ZERO, |output| output.delay());
                picture.delay = (later.as_secs_f64() * RATE as f64) as u64;
                picture.first_sound = Some(FirstSound { heard: ours + later, ours });
                drop(picture);
                (self.changed)();
            }
        }
        if self.running && self.output.as_ref().is_some_and(|output| output.has_moved()) {
            self.stop_output();
            self.start_output(|_| {});
        }
        let taken = self.queue.taken();
        let mut picture = lock(&self.picture);
        let heard = taken.saturating_sub(picture.delay);
        while picture.marks.get(1).is_some_and(|(at, _)| *at <= heard) {
            picture.marks.pop_front();
        }
        let all_taken = end.is_some_and(|end| taken >= end);
        let finished = all_taken && (picture.delay == 0 || end.is_some_and(|end| heard >= end));
        if all_taken {
            // Extra silence flows until the last sample has left the speakers.
            picture.delay = picture.delay.saturating_sub(RATE as u64 / 66);
        }
        drop(picture);
        if finished {
            self.last_use = Instant::now();
            self.end(self.turn);
            (self.changed)();
        } else if !all_taken && self.alive.1.elapsed() > if self.running { self.timing.patience } else { self.timing.patience / 4 } {
            if self.retried {
                self.stop_output();
                self.fail("No sound is coming out. Check the sound output in Control Center, then try again.");
            } else {
                self.retried = true;
                self.stop_output();
                self.start_output(|_| {});
            }
        }
    }

    /// Lets go of the sound output after a moment of quiet, and of the voice after a long one.
    fn rest(&mut self) -> bool {
        if self.running && self.last_use.elapsed() > Duration::from_millis(400) {
            self.stop_output();
        }
        let long = self.awake && !self.running && self.last_use.elapsed() >= self.timing.rest;
        if long {
            self.speaker.rest();
            self.set_awake(false);
            give_memory_back();
        }
        long
    }

    /// Ends the reading of one turn. A newer reading may already be waiting in
    /// line; what the picture says about that one must stay.
    fn end(&mut self, turn: u64) {
        let was_heard = self.session.take().is_some_and(|session| session.held.is_none());
        let taken = self.queue.taken();
        self.queue.hold(true);
        self.queue.clear();
        let mut picture = lock(&self.picture);
        if let Some(word) = picture.heard(taken).filter(|_| was_heard && picture.turn == turn) {
            picture.at = word.start;
        }
        picture.marks.clear();
        picture.asked = None;
        // `paused` stays: a pause just before the end still counts if the reading grows.
        if picture.turn == turn {
            picture.passage = None;
        }
    }

    fn fail(&mut self, problem: &str) {
        self.end(self.turn);
        let mut picture = lock(&self.picture);
        // What went wrong before a newer reading must not hide that one.
        if picture.turn == self.turn {
            picture.notice = Some((problem.into(), Instant::now()));
        }
        drop(picture);
        (self.changed)();
    }
}

/// How long the voice is silent after a part, in samples.
fn silence(gap: Gap, settings: &Settings) -> usize {
    let seconds = match gap {
        Gap::None => 0.0,
        Gap::Short => settings.silence * 0.6,
        Gap::Paragraph => settings.silence,
    };
    (seconds * RATE as f32) as usize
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
