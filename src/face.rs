//! The window program: started when there is something to show, told what to
//! show line by line, and gone again when it is not needed. Nothing here waits
//! for it, so a window that hangs or crashes never stops the voice.

use crate::app::{App, answer, later, wait};
use crate::mac::{self, Lane};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::LazyLock;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// What the user did in a window, one thing after the other.
static COMMANDS: LazyLock<Lane> = LazyLock::new(|| Lane::new(c"commands"));

#[derive(Default)]
pub struct Face {
    /// Where to put lines for it, while it runs.
    lines: Option<Sender<String>>,
    /// Its process number, or 0.
    pub app: i32,
    /// Counts the starts, so that news about an old one can be recognised.
    turn: u64,
    questions: u64,
    waiting: HashMap<u64, Sender<Value>>,
    /// The window that is open.
    pub window: Option<String>,
    /// When it ended without being asked to.
    falls: Vec<Instant>,
}

impl Face {
    pub fn is_open(&self) -> bool {
        self.lines.is_some()
    }

    pub fn say(&self, line: &Value) {
        if let Some(lines) = &self.lines {
            // It may just have ended; then there is nobody to tell.
            let _ = lines.send(line.to_string());
        }
    }

    /// Lets it end by itself.
    pub fn end(&mut self) {
        (self.lines, self.window, self.app) = (None, None, 0);
        self.waiting.clear();
    }

    fn ask(&mut self, mut question: Value, answer: Sender<Value>) {
        self.questions += 1;
        question["ask"] = json!(self.questions);
        self.waiting.insert(self.questions, answer);
        self.say(&question);
    }
}

impl App {
    pub fn start_face(&mut self) {
        self.face.falls.retain(|at| at.elapsed() < Duration::from_secs(60));
        if self.face.is_open() || self.face.falls.len() > 3 {
            return;
        }
        let (lines, inbox) = channel();
        self.face.lines = Some(lines);
        self.face.turn += 1;
        self.forget_told();
        let turn = self.face.turn;
        std::thread::spawn(move || attend(turn, &inbox));
    }

    fn face_ended(&mut self, turn: u64) {
        if turn != self.face.turn || !self.face.is_open() {
            return;
        }
        self.face.end();
        self.face.falls.push(Instant::now());
        (self.hands.drawing, self.stage.hovered) = (false, false);
        self.refresh();
    }

    pub fn show(&mut self, window: &'static str, step: u64) {
        self.start_face();
        self.refresh();
        self.face.ask(json!({ "do": "show", "window": window, "step": step }), channel().0);
    }
}

/// Looks after one run of the window program, on a thread of its own.
fn attend(turn: u64, inbox: &Receiver<String>) {
    mac::sign_in();
    let started = Command::new(crate::inside("Helpers/InfoTransfer")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
    let Ok(mut child) = started else { return later(move |app| app.face_ended(turn)) };
    let app = child.id() as i32;
    later(move |all| {
        if turn == all.face.turn && all.face.is_open() {
            all.face.app = app;
        }
    });
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            BufReader::new(out).lines().map_while(Result::ok).for_each(|line| heard(&line));
            later(move |app| app.face_ended(turn));
        });
    }
    if let Some(mut input) = child.stdin.take() {
        while let Ok(line) = inbox.recv() {
            if writeln!(input, "{line}").is_err() {
                break;
            }
        }
        leave(child, input);
    }
}

/// A closed line tells it to end; if it hangs, it is ended.
fn leave(mut child: Child, input: ChildStdin) {
    drop(input);
    for _ in 0..20 {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// One line from the window program: an answer, news, or a command.
fn heard(line: &str) {
    let Ok(said) = serde_json::from_str::<Value>(line) else { return };
    let on = said["on"] == true;
    match said["do"].as_str() {
        None => later(move |app| {
            if let Some(asked) = said["answer"].as_u64().and_then(|n| app.face.waiting.remove(&n)) {
                let _ = asked.send(said);
            }
        }),
        Some("window") => later(move |app| {
            app.face.window = said["name"].as_str().map(String::from);
            app.refresh();
        }),
        Some("hover") => later(move |app| {
            app.stage.hovered = on;
            app.refresh();
        }),
        Some("drawing") => later(|app| app.hands.drawing = true),
        Some("drew") => later(move |app| app.drew(serde_json::from_value(said["box"].clone()).ok())),
        // The letters of a picture do not move along when the user scrolls.
        Some("lose") => later(|app| {
            app.hands.reading = None;
            app.refresh();
        }),
        Some(_) => COMMANDS.run(move || {
            answer(&said);
        }),
    }
}

/// Asks the window program something, starting it if needed. Not for the main thread.
pub fn ask(question: Value) -> Result<Value, String> {
    let (give, answer) = channel();
    // Whoever asks how things are should hear it soon, even when the window hangs.
    let patience = Duration::from_secs(if question["do"] == "state" { 1 } else { 5 });
    later(move |app| {
        app.start_face();
        app.refresh();
        app.face.ask(question, give);
    });
    let mut answer = answer.recv_timeout(patience).map_err(|_| "the window did not answer".to_string())?;
    if let Some(problem) = answer["error"].as_str() {
        return Err(problem.into());
    }
    answer.as_object_mut().map(|all| all.remove("answer"));
    Ok(answer)
}

/// Waits until everything the user did in a window so far has been done.
pub fn settle() {
    let (give, done) = channel();
    COMMANDS.run(move || _ = give.send(()));
    let _ = done.recv_timeout(Duration::from_secs(5));
}

/// The same, but nothing when no window program is running.
pub fn ask_if_open(question: &Value) -> Result<Value, String> {
    if wait(|app| app.face.is_open())? { ask(question.clone()) } else { Ok(Value::Null) }
}
