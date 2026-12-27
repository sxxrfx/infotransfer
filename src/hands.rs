//! What the reading key does: a tap reads, and holding it opens the rest.

use crate::app::{self, App, EYES, later};
use crate::eyes::{self, EMPTY_BOX, Found, NOTHING, PASSWORD, Search};
use crate::mac::{self, Event, Lane, Point, Rect};
use crate::page::Size;
use crate::settings::Key;
use crate::{face, sight};
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock};

#[derive(Default)]
enum Seen {
    #[default]
    Waiting,
    Text(Arc<Found>),
    Nothing,
    Refused(&'static str),
}

#[derive(Default)]
pub struct Hands {
    request: u64,
    held: bool,
    /// A command named the app to read from. Then the pointer says nothing.
    named: bool,
    released: bool,
    used: bool,
    /// When the key went down and came up, on the clock of `mac::now`.
    since: u64,
    let_go: u64,
    seen: Seen,
    search: Option<Search>,
    /// This tap has paused a reading already.
    hushed: bool,
    /// The key was used in one of our own windows.
    inside: bool,
    /// The key is held long enough to show what else it can do.
    pub holding: bool,
    /// A box is being drawn.
    pub drawing: bool,
    /// A picture is being read, which takes a moment.
    pub looking: bool,
    /// Where that picture is.
    pub place: Point,
    /// The user scrolled it meanwhile, so its letters are no longer where they were.
    pub lost: bool,
    /// A command is finding its text, which can take a moment too.
    asking: bool,
    /// What is being read, and where its letters are.
    pub reading: Option<Arc<Found>>,
    /// The key that was kept from the other apps, until it comes up.
    pub taken: Option<i64>,
}

impl Hands {
    fn is_busy(&self) -> bool {
        self.held || self.released || self.looking || self.asking
    }
}

const RIGHT_OPTION: i64 = 61;
const FN_KEY: i64 = 63;
const ESCAPE: i64 = 53;
/// Each command with its arrow, and the key macOS makes of that arrow while Fn is held.
const ARROWS: [(&str, i64, i64); 4] = [("less", 123, 115), ("more", 124, 119), ("faster", 126, 116), ("slower", 125, 121)];

fn seconds(from: u64, to: u64) -> f64 {
    to.saturating_sub(from) as f64 / 1e9
}

impl App {
    fn reading_key(&self) -> (i64, u64) {
        if self.core.settings().key == Key::Fn { (FN_KEY, mac::FN) } else { (RIGHT_OPTION, mac::OPTION) }
    }

    /// One event from the keyboard or the pointer. Says whether it was meant for us alone.
    pub fn event(&mut self, event: Event) -> bool {
        match event.kind {
            mac::FLAGS => {
                self.modifiers(event, None);
                false
            }
            mac::KEY_DOWN => {
                if event.repeats && self.hands.taken == Some(event.code) {
                    return true;
                }
                self.hands.taken = None;
                if !event.repeats
                    && let Some(command) = self.meaning(event)
                {
                    self.hands.taken = Some(event.code);
                    self.use_key(command);
                    return true;
                }
                if self.hands.held && !self.hands.used {
                    self.cancel();
                }
                false
            }
            mac::KEY_UP => {
                let was_taken = self.hands.taken.take_if(|code| *code == event.code).is_some();
                self.take_keys();
                was_taken
            }
            // Once the hint is up, the pointer draws a box or presses a button in the bar.
            _ => {
                if self.hands.held && !self.hands.used && !self.hands.holding {
                    self.cancel();
                }
                false
            }
        }
    }

    /// What Escape and the arrows do now, if anything.
    fn meaning(&self, event: Event) -> Option<&'static str> {
        if event.flags & (mac::SHIFT | mac::CONTROL | mac::COMMAND) != 0 {
            return None;
        }
        if event.code == ESCAPE {
            return self.can_stop().then_some("stop");
        }
        let hands = &self.hands;
        let listens = (hands.held || hands.released) && !hands.looking && (self.core.is_busy() || self.is_resting());
        ARROWS.iter().find(|a| listens && (event.code == a.1 || event.code == a.2)).map(|a| a.0)
    }

    /// Whether Escape has something to stop.
    pub fn can_stop(&self) -> bool {
        self.hands.is_busy() || self.is_resting() || self.core.is_busy() || self.core.reader.snapshot().notice.is_some()
    }

    fn modifiers(&mut self, event: Event, other: Option<i32>) {
        let (key, flag) = self.reading_key();
        if event.code != key {
            if self.hands.held {
                self.cancel();
            }
            return;
        }
        match event.flags & (mac::SHIFT | mac::CONTROL | mac::OPTION | mac::COMMAND | mac::FN) {
            0 => self.up(event.at),
            flags if flags == flag => self.down(event, other),
            _ => self.cancel(),
        }
    }

    /// The same keys, pressed by a command.
    pub fn key(&mut self, what: &str, other: Option<i32>) -> Result<Value, String> {
        let (key, flag) = self.reading_key();
        let make = |kind, code, flags| mac::keystroke(kind, code, flags).ok_or_else(|| "macOS made no key event".to_string());
        if matches!(what, "down" | "tap") {
            self.modifiers(make(mac::FLAGS, key, flag)?, other);
        }
        if matches!(what, "up" | "tap") {
            self.modifiers(make(mac::FLAGS, key, 0)?, other);
        }
        let code = match ARROWS.iter().find(|a| a.0 == what) {
            _ if matches!(what, "down" | "up" | "tap") => return Ok(Value::Null),
            _ if what == "escape" => ESCAPE,
            Some(arrow) if key == FN_KEY => arrow.2,
            Some(arrow) => arrow.1,
            None => return Err("a key goes down, up or tap; the others are less, more, faster, slower and escape".into()),
        };
        let held = if self.hands.held { flag } else { 0 };
        let taken = self.event(make(mac::KEY_DOWN, code, held)?);
        self.event(make(mac::KEY_UP, code, held)?);
        Ok(json!({ "taken": taken }))
    }

    /// Nothing on its way may start any more.
    pub fn cancel(&mut self) {
        self.hands = Hands { request: self.core.reader.begin(), reading: self.hands.reading.take(), taken: self.hands.taken, ..Default::default() };
        self.refresh();
    }

    /// Also when it was held already: then macOS lost the release.
    fn down(&mut self, event: Event, other: Option<i32>) {
        self.hands = Hands { request: self.core.reader.begin(), reading: self.hands.reading.take(), held: true, named: other.is_some(), since: event.at, ..Default::default() };
        self.core.reader.wake();
        let (number, size, own) = (self.hands.request, self.core.settings().begin, self.face.app);
        let (is_idle, core) = (!self.core.is_busy(), self.core.clone());
        let place = (is_idle && other.is_none()).then_some(event.place);
        EYES.run(move || {
            let front = other.unwrap_or_else(mac::front_app);
            let inside = front != 0 && front == own;
            let search = Search::new(front, is_idle && other.is_some(), move || core.reader.is_current(number));
            let seen = match if inside { Ok(practice(own)) } else { find(&search, place, size) } {
                Ok(Some(found)) => Seen::Text(Arc::new(found)),
                Ok(None) => Seen::Nothing,
                Err(refusal) => Seen::Refused(refusal),
            };
            later(move |app| {
                if number != app.hands.request || app.hands.used {
                    return;
                }
                if let Seen::Text(found) = &seen {
                    app.core.prepare(&found.request(&json!(size)));
                }
                (app.hands.seen, app.hands.inside, app.hands.search) = (seen, inside, Some(search));
                app.act();
            });
        });
        app::after(0.35, move |app| {
            if app.hands.held && number == app.hands.request {
                app.hands.holding = true;
                app.refresh();
            }
        });
        self.refresh();
    }

    fn up(&mut self, at: u64) {
        if !self.hands.held {
            return;
        }
        // A slow tap is still a tap; a long look at the hint is not.
        let tapped = !self.hands.used && (!self.hands.holding || seconds(self.hands.since, at) < 0.7);
        (self.hands.held, self.hands.holding) = (false, false);
        // The pointer may still be drawing, or its box is being looked at.
        if self.hands.drawing || self.hands.looking {
            return self.refresh();
        }
        if !tapped {
            return self.cancel();
        }
        (self.hands.released, self.hands.let_go) = (true, at);
        // Silence at once. The app in front may take long to say what is selected.
        if self.core.reader.is_going() {
            self.core.reader.pause();
            self.hands.hushed = true;
        }
        self.act();
        self.refresh();
    }

    /// Escape, or an arrow while the key is held.
    fn use_key(&mut self, command: &'static str) {
        // Another speed is written to the disk, and Escape must not wait for that.
        static CHANGES: LazyLock<Lane> = LazyLock::new(|| Lane::new(c"changes"));
        if command == "stop" {
            return self.stop();
        }
        (self.hands.used, self.hands.holding, self.hands.seen) = (true, true, Seen::Nothing);
        let core = self.core.clone();
        CHANGES.run(move || _ = core.run(&json!({ "do": command })));
        self.refresh();
    }

    /// Acts once the key is up and it is known what there is to read.
    fn act(&mut self) {
        if !self.hands.released || matches!(self.hands.seen, Seen::Waiting) {
            return;
        }
        self.hands.released = false;
        match std::mem::take(&mut self.hands.seen) {
            // A pause came after this tap.
            _ if !self.core.reader.is_current(self.hands.request) => {}
            Seen::Text(found) => self.read(found, None, true),
            _ if self.hands.hushed => {}
            _ if self.core.is_busy() => self.core.reader.toggle(),
            Seen::Refused(refusal) => self.tell(refusal),
            _ if self.hands.inside => {}
            _ if self.hands.named => self.tell(NOTHING),
            _ => {
                let (exactly, own) = (self.core.settings().begin == Size::Sentence, self.face.app);
                let (place, search) = (mac::pointer(), self.hands.search.take());
                self.look(place, NOTHING, move || {
                    let seen = sight::page(place, None, exactly, own);
                    if matches!(seen, Ok(Some(_))) {
                        return seen;
                    }
                    // An app that has only just been asked to speak may have begun meanwhile.
                    match search.map(|search| eyes::selection(&search.last())) {
                        None | Some(Ok(None)) => seen,
                        Some(answer) => answer,
                    }
                });
            }
        }
        self.refresh();
    }

    /// A command begins to look for its text. Its number must come back with what it finds.
    pub fn ask(&mut self) -> u64 {
        self.cancel();
        self.hands.asking = true;
        self.refresh();
        self.hands.request
    }

    /// The command with this number knows now what there is to read. Says
    /// whether that still counts: Escape or something newer may have come first.
    pub fn asked(&mut self, number: u64) -> bool {
        if number == self.hands.request {
            self.hands.asking = false;
            self.refresh();
        }
        self.core.reader.is_current(number)
    }

    /// Reads what a command found.
    pub fn answer(&mut self, number: u64, found: Result<Option<Found>, String>, size: Option<Value>) -> Result<Value, String> {
        if !self.asked(number) {
            return Ok(json!({ "late": true }));
        }
        let answer = match found {
            Ok(Some(found)) => {
                self.read(Arc::new(found), size, false);
                Ok(json!({ "text": self.core.state()["text"] }))
            }
            Ok(None) => {
                self.core.reader.tell(NOTHING);
                Err(NOTHING.into())
            }
            Err(problem) => Err(problem),
        };
        self.refresh();
        answer
    }

    /// Reads a text that is nowhere on the screen, so there is no more of it either.
    pub fn read_alone(&mut self, request: &Value) -> Value {
        self.cancel();
        self.hands.reading = None;
        let answer = self.core.run(request);
        self.refresh();
        answer
    }

    /// Reads what was found, unless something newer began meanwhile.
    pub fn read(&mut self, found: Arc<Found>, size: Option<Value>, tap: bool) {
        static PAGES: LazyLock<Lane> = LazyLock::new(|| Lane::new(c"pages"));
        let mut request = found.request(&size.unwrap_or_else(|| json!(self.core.settings().begin)));
        let waited = if tap { seconds(self.hands.let_go, mac::now()) } else { 0.0 };
        request["do"] = json!("read");
        (request["tap"], request["request"], request["waited"]) = (json!(tap), json!(self.hands.request), json!(waited));
        request["hushed"] = json!(self.hands.hushed);
        let answer = self.core.run(&request);
        let Some(id) = answer["reading"].as_u64() else { return };
        self.hands.reading = Some(found.clone());
        PAGES.run(move || {
            let Some(page) = found.page() else { return };
            later(move |app| {
                let mut around = page.request(&json!(Size::Page));
                (around["do"], around["reading"]) = (json!("around"), json!(id));
                if !app.core.run(&around)["sizes"].is_null() {
                    app.hands.reading = Some(Arc::new(page));
                }
                app.refresh();
            });
        });
    }

    /// Reads from a picture, and says so while it takes.
    fn look(&mut self, place: Point, nothing: &'static str, find: impl FnOnce() -> Result<Option<Found>, &'static str> + Send + 'static) {
        let number = self.hands.request;
        (self.hands.looking, self.hands.place, self.hands.lost) = (true, place, false);
        EYES.run(move || {
            let result = find();
            later(move |app| {
                if number != app.hands.request || !app.hands.looking {
                    return;
                }
                app.hands.looking = false;
                match result {
                    _ if !app.core.reader.is_current(number) => {}
                    Ok(Some(found)) => app.read(Arc::new(found), None, false),
                    Ok(None) => app.tell(nothing),
                    Err(refusal) => app.tell(refusal),
                }
                if app.hands.lost {
                    app.hands.reading = None;
                }
                app.refresh();
            });
        });
    }

    /// The pointer was let go, with a box or without one.
    pub fn drew(&mut self, area: Option<Rect>) {
        // Escape may have ended it meanwhile.
        if !std::mem::replace(&mut self.hands.drawing, false) {
            return;
        }
        let Some(area) = area else {
            if !self.hands.held {
                self.cancel();
            }
            return;
        };
        self.hands.used = true;
        self.hands.request = self.core.reader.begin();
        let own = self.face.app;
        self.look(area.middle(), EMPTY_BOX, move || sight::boxed(area, own));
        self.refresh();
    }
}

/// The selection, otherwise the paragraph at a place.
fn find(search: &Search, place: Option<Point>, size: Size) -> Result<Option<Found>, &'static str> {
    let selected = eyes::selection(search);
    if !matches!(selected, Ok(None) | Err(PASSWORD)) {
        return selected;
    }
    let block = place.map_or(Ok(None), |place| eyes::block(place, None, size <= Size::Sentence, search))?;
    if block.is_some() { Ok(block) } else { selected }
}

/// The practice sentence of the first launch: what is selected of it, or all.
fn practice(own: i32) -> Option<Found> {
    let answer = face::ask(json!({ "do": "practice" })).ok()?;
    let mut found = Found::still(vec![serde_json::from_value(answer["sentence"].clone()).ok()?], own)?;
    (found.at, found.picture) = (answer["whole"].as_bool()?.then_some(0), None);
    Some(found)
}
