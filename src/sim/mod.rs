//! A pretend Mac for tests. The whole core runs on it as it is: its threads,
//! its time, its disk, the other apps and the programs it starts are made up,
//! so a minute takes a millisecond and every fault can be ordered.

pub mod apps;
pub mod contract;
pub mod disk;
pub mod fibers;
pub mod line;
pub mod mac;
pub mod programs;
pub mod sound;
pub mod world;

use crate::command::folder;
use crate::mac::{Event, FLAGS, KEY_DOWN, KEY_UP, OPTION, Point, Watcher, Wish};
use fibers::Shared;
use programs::Run;
use serde_json::{Value, json};
use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::CStr;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::rc::Rc;
use world::mpsc::{Receiver, channel};

/// The number of the app's own program.
pub const APP: i32 = 1000;

#[derive(Default)]
pub struct Mac {
    flags: HashMap<usize, bool>,
    once: HashMap<usize, Box<dyn Any>>,
    lanes: HashMap<&'static CStr, Shared<VecDeque<fibers::Work>>>,
    count: u64,
    pub disk: disk::Disk,
    pub sound: sound::Sound,
    pub may_see_text: bool,
    pub may_see_screen: bool,
    pub pointer: Point,
    /// The front one first.
    pub apps: Vec<Rc<apps::App>>,
    /// How many questions the apps did not answer in time.
    pub late: u32,
    pub watchers: Vec<Watcher>,
    wished: Option<fn(Wish)>,
    announced: Vec<(String, fn())>,
    /// The longest time that the main thread was busy with one thing.
    longest: u64,
    /// The programs that were started, and those that have ended.
    pub started: Vec<(i32, String)>,
    ended: HashMap<i32, i32>,
    /// Set when the app has ended by itself.
    pub exited: Option<i32>,
    /// What was opened outside the app, such as a list in System Settings.
    pub opened: Vec<String>,
    pub opens_at_login: bool,
    pub refuses_login: bool,
    pub copied: Copied,
    pub shown: Shown,
    /// The window program's line to the core.
    says: Option<Rc<RefCell<programs::ChildStdin>>>,
    programs: i32,
    /// The environment that the app starts with.
    pub env: BTreeMap<&'static str, String>,
    /// The window program is missing.
    pub has_no_window: bool,
    pub sight: Sight,
}

#[derive(Clone, Default)]
pub struct Copied {
    pub text: Option<String>,
    pub is_secret: bool,
    /// How long the window program takes to look, in nanoseconds.
    pub slow: u64,
}

/// What the user sees of the window program.
#[derive(Clone, Default)]
pub struct Shown {
    pub id: i32,
    pub state: Value,
    pub line: Vec<String>,
    pub now: u64,
    pub mark: Value,
    pub marks: usize,
    pub window: Option<String>,
}

/// What the helper sees in a picture.
#[derive(Clone, Default)]
pub struct Sight {
    pub slow: u64,
    /// Nothing when macOS gives no picture.
    pub seen: Option<Value>,
    /// How long it goes on after its answer.
    pub prepares: u64,
    pub asked: Vec<Vec<String>>,
}

thread_local!(static MAC: RefCell<Mac> = RefCell::default());

pub fn mac<T>(work: impl FnOnce(&mut Mac) -> T) -> T {
    MAC.with_borrow_mut(work)
}

impl Mac {
    /// A number for a program that starts.
    fn number(&mut self) -> i32 {
        self.programs += 1;
        APP + self.programs
    }
    fn speak_up(&mut self, id: i32) -> bool {
        // Chromium's apps say that they do not know this, and do it.
        let app = self.apps.iter().find(|app| app.id == id);
        app.inspect(|app| app.speaks.set(app.speaks.get().min(fibers::now() + app.wakes.get())));
        false
    }
}

/// Runs a test on a pretend Mac a few times, each time with other interference.
#[track_caller]
pub fn on_a_mac(test: impl Fn()) {
    let tries = std::env::var("TRIES").ok().and_then(|n| n.parse().ok()).unwrap_or(4);
    (0..tries).for_each(|seed| once(seed, [0, 64, 8, 2][seed as usize % 4], &test));
}

pub fn once(seed: u64, eager: u64, test: impl FnOnce()) {
    let clean = || {
        crate::app::forget();
        let old = MAC.take();
        drop(old);
    };
    let fresh = Mac { may_see_text: true, may_see_screen: true, env: BTreeMap::from([("HOME", "/Users/anna".into())]), sight: Sight { seen: Some(json!([])), ..Sight::default() }, ..Mac::default() };
    MAC.set(fresh);
    let checked = || {
        test();
        let longest = mac(|m| m.longest) as f64 / 1e9;
        assert!(longest < 0.05, "the keyboard waited {longest} seconds for the main thread");
    };
    fibers::world(seed, eager, checked, clean);
}

// MARK: Programs

fn behaviour(program: &Path, args: &[String]) -> Option<fn(Run) -> i32> {
    match program.file_name()?.to_str()? {
        _ if args.first().is_some_and(|arg| arg == "--login") => Some(login),
        "InfoTransfer" if mac(|m| m.has_no_window) => None,
        "InfoTransfer" => Some(window_program),
        "Sight" => Some(sight),
        "open" => Some(|run| {
            mac(|m| m.opened.extend(run.args));
            0
        }),
        "cua-driver" => Some(|run| BufReader::new(run.input).lines().count() as i32),
        _ => None,
    }
}

fn login(mut run: Run) -> i32 {
    fibers::sleep(20_000_000);
    let is_on = mac(|m| {
        if !m.refuses_login && run.args[1] != "ask" {
            m.opens_at_login = run.args[1] == "on";
        }
        m.opens_at_login
    });
    let _ = writeln!(run.out, "{}", if is_on { "on" } else { "off" });
    0
}

fn sight(mut run: Run) -> i32 {
    let sight = mac(|m| {
        m.sight.asked.push(run.args.clone());
        m.sight.clone()
    });
    fibers::sleep(10_000_000 + sight.slow);
    let Some(seen) = sight.seen else { return 1 };
    let _ = writeln!(run.out, "{seen}");
    drop(run.out);
    fibers::sleep(sight.prepares);
    0
}

/// Does with a line what the real window program does.
fn window_program(run: Run) -> i32 {
    fibers::sleep(60_000_000 + fibers::below(60_000_000));
    let out = Rc::new(RefCell::new(run.out));
    let says = |line: Value| {
        contract::check(&line);
        _ = writeln!(out.borrow_mut(), "{line}");
    };
    let old = mac(|m| (std::mem::replace(&mut m.shown, Shown { id: run.id, ..Shown::default() }), m.says.replace(out.clone())));
    drop(old);
    let _gone = Gone(run.id);
    for line in BufReader::new(run.input).lines().map_while(Result::ok) {
        fibers::sleep(200_000);
        let mut said: Value = serde_json::from_str(&line).unwrap();
        if said["ask"].is_number() {
            let mut answer = answer(&said, &says);
            contract::check(&answer);
            answer["answer"] = said["ask"].take();
            _ = writeln!(out.borrow_mut(), "{answer}");
            continue;
        }
        contract::check(&said);
        mac(|m| match &mut said {
            Value::Object(said) if said.contains_key("state") => m.shown.state = said["state"].take(),
            Value::Object(said) if said.contains_key("line") => {
                (m.shown.line, m.shown.now) = (serde_json::from_value(said["line"].take()).unwrap(), said["now"].as_u64().unwrap());
            }
            said => {
                m.shown.mark = said["mark"].take();
                m.shown.marks += usize::from(!m.shown.mark.is_null());
            }
        });
    }
    0
}

/// However the window program ends, what it showed is gone, and its line is closed.
struct Gone(i32);

impl Drop for Gone {
    fn drop(&mut self) {
        let says = mac(|m| (m.shown.id == self.0).then(|| (std::mem::take(&mut m.shown), m.says.take())));
        drop(says);
    }
}

fn answer(question: &Value, says: &impl Fn(Value)) -> Value {
    let shown = mac(|m| m.shown.clone());
    let show = |name: Option<&str>| {
        mac(|m| m.shown.window = name.map(String::from));
        says(json!({ "do": "window", "name": name }));
    };
    match question["do"].as_str().unwrap() {
        "show" => {
            show(question["window"].as_str());
            if shown.state["login"].is_null() {
                says(json!({ "do": "login" }));
            }
        }
        "close" => {
            if shown.window.as_deref() == Some("welcome") {
                says(json!({ "do": "set", "welcomed": true }));
            }
            show(None);
        }
        "state" => return json!({ "window": shown.window, "step": 1, "controls": [], "bar": [], "bar_text": null, "marked": !shown.mark.is_null(), "menu_bar": false, "practised": null, "window_memory_mb": 40.5 }),
        "clipboard" => {
            let copied = mac(|m| m.copied.clone());
            fibers::sleep(copied.slow);
            return json!({ "hidden": copied.is_secret, "text": copied.text });
        }
        "practice" => {
            let words: Vec<_> = PRACTICE.split(' ').scan(0, |at, word| Some((*at, word, *at += word.len() + 1))).collect();
            let place = |at: usize, long: usize| json!([[at * 10, 500], [long * 10, 20]]);
            let words: Vec<_> = words.iter().map(|(at, word, ())| json!({ "from": at, "length": word.len(), "place": place(*at, word.len()) })).collect();
            return json!({ "whole": true, "sentence": { "text": PRACTICE, "frame": place(0, PRACTICE.len()), "words": words } });
        }
        "draw" => {
            says(json!({ "do": "drawing" }));
            says(json!({ "do": "drew", "box": question["box"] }));
        }
        _ => {}
    }
    json!({})
}

pub const PRACTICE: &str = "The first warm week of spring brings the cherry trees into flower.";

// MARK: What a user does

/// Opens the app and waits until it answers.
pub fn open_app(settings: Value) {
    disk::write(folder().join("settings.json"), settings.to_string()).unwrap();
    open_again();
}

pub fn open_again() {
    // A new program knows nothing of the one before.
    mac(|m| {
        m.flags.clear();
        m.once.clear();
        m.lanes.clear();
        m.exited = None;
    });
    fibers::spawn(APP, || _ = crate::app::run());
    until("the app answers", || state()["ok"] == true);
}

pub fn wait(seconds: f64) {
    fibers::sleep((seconds * 1e9) as u64);
}

#[track_caller]
pub fn until(what: &str, done: impl Fn() -> bool) {
    within(10.0, what, done);
}

#[track_caller]
pub fn within(seconds: f64, what: &str, done: impl Fn() -> bool) {
    let end = fibers::now() + (seconds * 1e9) as u64;
    while !done() {
        assert!(fibers::now() < end, "waited {seconds} seconds until {what}: {:#}", state());
        wait(0.005);
    }
}

/// Sends a command, as the command line does, and does not wait for the answer.
pub fn send(request: Value) -> Receiver<Value> {
    let (give, answer) = channel();
    fibers::spawn(APP, move || _ = give.send(crate::app::answer(&request)));
    answer
}

pub fn ask(request: Value) -> Value {
    send(request).recv().unwrap_or(json!({ "ok": false, "error": "it has closed" }))
}

pub fn run(name: &str) -> Value {
    ask(json!({ "do": name }))
}

pub fn read(text: &str) -> Value {
    ask(json!({ "do": "read", "text": text }))
}

pub fn state() -> Value {
    run("state")
}

/// The same as in `state`, without asking anybody.
pub fn status() -> String {
    crate::app::core().map_or("closed".into(), |core| format!("{:?}", core.reader.snapshot().status).to_lowercase())
}

pub fn shown() -> Shown {
    mac(|m| m.shown.clone())
}

/// Speaks for the window program.
pub fn window_says(line: Value) {
    contract::check(&line);
    let says = mac(|m| m.says.clone()).expect("the window program runs");
    let _ = writeln!(says.borrow_mut(), "{line}");
}

/// Something the user does with the keyboard or the pointer. Says whether the
/// app kept it from the others.
pub fn input(event: Event) -> bool {
    let (give, taken) = channel();
    fibers::on_main(move || {
        let calls: Vec<_> = mac(|m| m.watchers.iter().filter(|w| w.is_on && w.kinds.contains(&event.kind)).map(|w| (w.takes, w.call)).collect());
        let taken = calls.into_iter().fold(false, |taken, (takes, call)| call(event) && takes || taken);
        let _ = give.send(taken);
    });
    taken.recv().unwrap_or(false)
}

fn event(kind: u32, code: i64, flags: u64) -> Event {
    crate::mac::keystroke(kind, code, flags).unwrap()
}

pub const RIGHT_OPTION: i64 = 61;
pub const ESCAPE: i64 = 53;

pub fn key_down() {
    input(event(FLAGS, RIGHT_OPTION, OPTION));
}
pub fn key_up() {
    input(event(FLAGS, RIGHT_OPTION, 0));
}
pub fn tap() {
    key_down();
    wait(0.08);
    key_up();
}

/// Presses and lets go of another key, with some held down.
pub fn press(code: i64, flags: u64) -> bool {
    let taken = input(event(KEY_DOWN, code, flags));
    wait(0.03);
    assert_eq!(input(event(KEY_UP, code, flags)), taken, "an app must get both halves of a key, or none");
    taken
}

pub fn escape() -> bool {
    press(ESCAPE, 0)
}

pub fn wish(wish: Wish) {
    let call = mac(|m| m.wished).unwrap();
    fibers::on_main(move || call(wish));
}

/// Moves the text of the front app up by so much, counted from its start.
pub fn scroll(by: f64) {
    mac(|m| m.apps[0].scrolled.set(by));
}

pub fn until_ended() {
    let end = fibers::now() + 10_000_000_000;
    while mac(|m| m.exited).is_none() {
        assert!(fibers::now() < end, "the app does not end");
        wait(0.005);
    }
}

/// Changes a permission, and announces it as macOS does.
pub fn allow_text(on: bool) {
    let calls: Vec<_> = mac(|m| {
        m.may_see_text = on;
        m.announced.iter().map(|a| a.1).collect()
    });
    calls.into_iter().for_each(fibers::on_main);
}

/// The words heard so far.
pub fn heard() -> Vec<sound::Heard> {
    mac(|m| m.sound.heard())
}
pub fn words() -> String {
    heard().into_iter().map(|h| h.word).collect::<Vec<_>>().join(" ")
}

/// Whether one program still runs.
pub fn is_running(program: i32) -> bool {
    fibers::count(program) > 0
}
