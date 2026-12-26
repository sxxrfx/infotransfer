//! The one set of commands. The windows, the key and the command line all use it.

use crate::page::{Page, Passage, Size, byte_at, find_again};
use crate::player::{Nowhere, Output, Queue, Speakers, wants_own};
use crate::reader::{Reader, Status, Timing};
use crate::settings::{SPEEDS, Settings, Store};
use crate::speaker::Heart;
use crate::text::{Entry, length16};
use serde_json::{Map, Value, json};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

/// Name, what it takes, what it does.
const COMMANDS: &[(&str, &[&str], &str)] = &[
    ("state", &[], "What is happening now, and every setting"),
    ("read", &["text"], "Read a text aloud; - takes it from standard input"),
    ("read-selection", &["pid"], "Read what is selected in the front app, or in the app with this process number"),
    ("read-clipboard", &[], "Read what was copied"),
    ("read-point", &["x", "y", "size", "pid"], "Read what is at a place on the screen: a sentence, paragraph, section or page"),
    ("read-area", &["x", "y", "width", "height"], "Read the text in a part of the screen, pictures included"),
    ("less", &[], "Read less: a word, a sentence, a paragraph, a section or the page"),
    ("more", &[], "Read more, going on from the same word"),
    ("size", &["name"], "Read this much; the same size again starts it over"),
    ("again", &[], "Read the last piece again"),
    ("pause", &[], "Pause"),
    ("resume", &[], "Go on"),
    ("stop", &[], "Stop"),
    ("faster", &[], "Read a little faster"),
    ("slower", &[], "Read a little slower"),
    ("sample", &[], "Hear the voice as it is set now"),
    ("set", &["name", "value"], "Change settings, for example: set speed=1.5 begin=page"),
    ("say-as", &["word", "say"], "Teach a word"),
    ("forget", &["word"], "Forget a taught word"),
    ("key", &["what", "pid"], "Act as the reading key: down, up or tap; or as another key: less, more, faster, slower, escape"),
    ("draw", &["x", "y", "width", "height"], "Draw a box while the reading key is held down"),
    ("show", &["window", "step"], "Open welcome or settings"),
    ("close", &[], "Close the open window"),
    ("press", &["name"], "Press a button or choice in the open window or the reading bar by its name"),
    ("screenshot", &["path", "window", "look"], "Save a picture of the open window, the bar or the marks, light or dark"),
    ("login", &["on"], "Say whether the app opens when you log in, or turn that on or off"),
    ("drive", &["on"], "Start or stop cua-driver, for clicking in other apps"),
    ("wait", &["for", "seconds"], "Wait until it is idle, reading or paused"),
    ("quit", &[], "Quit"),
    ("help", &[], "This list"),
];

/// Every command, what it takes and what it does.
pub fn help() -> Value {
    let list = COMMANDS.iter().map(|(name, takes, what)| json!({ "do": name, "takes": takes, "what": what }));
    json!({ "ok": true, "commands": list.collect::<Vec<_>>() })
}

const SAMPLE: &str = "This is how fast I will read to you.\n\nAnd that was the silence between two paragraphs.";

/// Called whenever the windows should look again.
pub type Changed = Arc<dyn Fn() + Send + Sync>;

/// What is being read, or was read last, and the page it is part of.
struct Scope {
    /// Stays the same when another size of the text is read.
    id: u64,
    /// The reader's turn. After a stop there is another one, and nothing to come back to.
    turn: u64,
    /// The selection the reading was started with; the same one again means pause.
    asked: Option<String>,
    page: Page,
    /// Where each letter of the text before is in `page`, until the reader counts in `page` too.
    places: Weak<Vec<usize>>,
    /// Whether `page` is all there is, or only the piece known so far.
    whole: bool,
    /// The piece the user chose, and where the reading began.
    own: Range<usize>,
    start: usize,
    /// `None` is the chosen piece itself.
    size: Option<Size>,
    /// There is no chosen piece to go back to: the user pointed, or chose exactly one of the sizes.
    pointed: bool,
}

impl Scope {
    fn new(request: &Value) -> Result<Self, String> {
        let text = request["text"].as_str().ok_or("text is missing")?;
        let size: Option<Size> = serde_json::from_value(request["size"].clone()).map_err(|_| "there is no such size")?;
        let page = Page::new(text, &places(&request["heads"]));
        let at = byte_at(text, request["at"].as_u64().unwrap_or(0) as usize);
        let own = size.map_or(0..text.len(), |size| page.cut(at, size.min(Size::Paragraph)));
        let mut scope = Scope { id: 0, turn: 0, asked: size.is_none().then(|| text.into()), whole: request["whole"] == true, start: own.start, own, size, pointed: size.is_some(), places: Weak::new(), page };
        scope.settle();
        Ok(scope)
    }

    /// On a small page some sizes are the same; then the one on offer counts.
    fn settle(&mut self) {
        let sizes = self.sizes();
        if self.pointed && !sizes.contains(&self.size) {
            self.size = sizes.iter().find(|s| **s > self.size).or(sizes.last()).copied().flatten();
        }
    }

    fn sizes(&self) -> Vec<Option<Size>> {
        let all = if self.whole { self.page.sizes() } else { vec![Size::Word, Size::Sentence, Size::Paragraph, Size::Section, Size::Page] };
        match (self.pointed, self.whole) {
            (true, _) => all.into_iter().map(Some).collect(),
            (_, false) => vec![],
            _ if self.own.len() == self.page.text.len() => vec![],
            _ => [None].into_iter().chain(all.into_iter().filter(|s| *s >= Size::Paragraph).map(Some)).collect(),
        }
    }

    fn passage(&self, at: usize) -> Passage {
        Passage { text: self.page.text.clone(), range: self.size.map_or(self.own.clone(), |size| self.page.cut(at, size)) }
    }

    fn start16(&self) -> usize {
        length16(&self.page.text[..self.start])
    }
}

fn places(list: &Value) -> Vec<usize> {
    list.as_array().into_iter().flatten().filter_map(|at| at.as_u64().map(|at| at as usize)).collect()
}

fn size_name(size: Option<Size>) -> Value {
    size.map_or(json!("selection"), |size| json!(size))
}

pub struct Core {
    pub reader: Reader,
    scope: Mutex<Option<Scope>>,
    /// Locked for as long as a change takes to reach the disk.
    store: Mutex<Store>,
    /// Never locked for long: the keyboard waits for it.
    settings: Mutex<Settings>,
    changed: Changed,
}

pub struct Options {
    pub folder: PathBuf,
    /// Where the voice and `words.bin` are.
    pub voice: PathBuf,
    /// Settings of the first version, copied once when there are none yet.
    pub first_version: Option<PathBuf>,
    /// For tests: no sound output is opened, or only the Mac's own at volume zero.
    pub silent: bool,
}

impl Core {
    pub fn new(options: Options, changed: Changed) -> Self {
        let store = Store::new(&options.folder);
        let (mut settings, repaired) = store.load();
        let fresh = settings == Settings::default() && !options.folder.join("settings.json").exists();
        if fresh && let Some(old) = options.first_version.as_deref().and_then(Store::from_first_version) {
            settings = old;
        }
        let queue = Arc::new(Queue::new(options.silent));
        let output: Box<dyn Output> = if options.silent && !wants_own() { Box::<Nowhere>::default() } else { Box::<Speakers>::default() };
        let reader = Reader::new(
            Box::new(Heart::new(options.voice)),
            output,
            queue,
            settings.clone(),
            Timing::default(),
            {
                let changed = changed.clone();
                move || changed()
            },
        );
        if let Some(repaired) = repaired {
            reader.tell(repaired);
        }
        Core { reader, scope: Mutex::new(None), store: Mutex::new(store), settings: Mutex::new(settings), changed }
    }

    pub fn settings(&self) -> MutexGuard<'_, Settings> {
        self.settings.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn scope(&self) -> MutexGuard<'_, Option<Scope>> {
        let mut scope = self.scope.lock().unwrap_or_else(PoisonError::into_inner);
        if scope.as_ref().is_some_and(|scope| scope.turn != self.reader.turn()) {
            *scope = None;
        }
        scope
    }

    /// Gets ready for a `read` that is likely to follow.
    pub fn prepare(&self, request: &Value) {
        self.reader.wake();
        if let Ok(scope) = Scope::new(request) {
            self.reader.prepare(scope.passage(scope.start), scope.start16());
        }
    }

    fn read(&self, request: &Value) -> Result<Value, String> {
        if request["request"].as_u64().is_some_and(|number| !self.reader.is_current(number)) {
            return Ok(json!({ "late": true }));
        }
        let mut now = self.scope();
        let same = now.as_ref().is_some_and(|now| now.asked.is_some() && now.asked.as_deref() == request["text"].as_str());
        if request["tap"] == true && same && self.is_busy() {
            if request["hushed"] != true {
                self.reader.toggle();
            }
            return Ok(Value::Null);
        }
        let mut scope = Scope::new(request)?;
        let waited = Duration::from_secs_f64(request["waited"].as_f64().unwrap_or(0.0).clamp(0.0, 60.0));
        scope.turn = self.reader.read_since(Instant::now() - waited, scope.passage(scope.start), scope.start16(), None)?;
        // Turns are never used twice, also not after a stop.
        scope.id = scope.turn;
        let answer = json!({ "reading": scope.id });
        *now = Some(scope);
        Ok(answer)
    }

    /// The page around what is being read has been found.
    fn around(&self, request: &Value) -> Result<Value, String> {
        let mut now = self.scope();
        let Some(scope) = now.as_mut().filter(|now| request["reading"] == now.id && !now.whole) else {
            return Ok(json!({ "late": true }));
        };
        let text = request["text"].as_str().ok_or("text is missing")?;
        let found = find_again(&scope.page.text, text, request["at"].as_u64().unwrap_or(0) as usize).ok_or("this text is not on that page")?;
        let old = &scope.page.text;
        let start = |at: usize| byte_at(text, found.get(length16(&old[..at])).copied().unwrap_or(0));
        let end = |at: usize| byte_at(text, found[length16(&old[..at]).max(1) - 1] + 1);
        (scope.own, scope.start) = (start(scope.own.start)..end(scope.own.end), start(scope.start));
        (scope.page, scope.whole) = (Page::new(text, &places(&request["heads"])), true);
        let chosen = text[scope.own.clone()].trim();
        if scope.size.is_none()
            && let Some(size) = scope.page.sizes().into_iter().find(|size| &text[scope.page.cut(scope.start, *size)] == chosen)
        {
            (scope.size, scope.pointed) = (Some(size), true);
        }
        scope.settle();
        let passage = scope.passage(scope.start);
        // A short heading can be over before the rest of its page is known.
        let on = (passage.range.end > scope.own.end).then(|| length16(&text[..scope.own.end]));
        let found = Arc::new(found);
        scope.places = Arc::downgrade(&found);
        self.reader.grow(passage, Some(found), on, scope.turn);
        Ok(json!({ "sizes": scope.sizes().into_iter().map(size_name).collect::<Vec<_>>() }))
    }

    /// Reads another size of the same text. More goes on from the same word.
    fn resize(&self, choose: impl FnOnce(&[Option<Size>], usize) -> Result<usize, String>) -> Result<Value, String> {
        let mut now = self.scope();
        let scope = now.as_mut().ok_or("nothing has been read yet")?;
        let sizes = scope.sizes();
        let old = sizes.iter().position(|s| *s == scope.size).ok_or("this text has no other sizes")?;
        let new = choose(&sizes, old)?;
        let (places, now) = (scope.places.upgrade(), self.reader.snapshot());
        let counts_here = now.page.is_none_or(|page| Arc::ptr_eq(&page, &scope.page.text));
        let at = places.filter(|_| !counts_here).map_or(now.at, |places| places.get(now.at).copied().unwrap_or(0));
        let at = byte_at(&scope.page.text, at);
        let before = scope.passage(at).range;
        scope.size = sizes[new];
        let passage = scope.passage(at);
        let on = new > old && self.is_busy();
        let holds = passage.range.start <= before.start && passage.range.end >= before.end;
        let from = length16(&scope.page.text[..if on { at } else { passage.range.start }]);
        scope.start = passage.range.start;
        if on && holds {
            self.reader.grow(passage, None, Some(from), scope.turn);
            self.reader.resume();
        } else {
            scope.turn = self.reader.read_since(Instant::now(), passage, from, Some(scope.turn))?;
        }
        Ok(json!({ "size": size_name(scope.size) }))
    }

    fn change(&self, edit: impl FnOnce(&Settings) -> Result<Settings, String>) -> Result<Value, String> {
        let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        let old = self.settings().clone();
        let new = edit(&old)?;
        if new != old {
            // The change counts at once, even if the disk is full.
            *self.settings() = new.clone();
            self.reader.set(new.clone());
            if let Err(problem) = store.save(&new) {
                self.reader.tell("This change could not be saved, so it will be lost when InfoTransfer closes.");
                return Err(format!("not saved: {problem}"));
            }
        }
        Ok(json!({ "settings": new }))
    }

    /// Everything the core knows.
    pub fn state(&self) -> Value {
        let now = self.reader.snapshot();
        let said = now.passage.as_ref().zip(now.word.clone()).map(|(passage, word)| {
            let units: Vec<u16> = passage.text.encode_utf16().skip(word.start).take(word.len()).collect();
            json!({ "from": word.start, "to": word.end, "text": String::from_utf16_lossy(&units) })
        });
        let scope = self.scope();
        let sizes = scope.as_ref().map(Scope::sizes).unwrap_or_default();
        // What was read last can still be read again.
        let piece = now.passage.or_else(|| scope.as_ref().map(|s| s.passage(s.start)));
        json!({
            "ok": true,
            "status": now.status,
            "text": piece.as_ref().map(Passage::as_str),
            // Where that text starts in its page; words are counted in the page too.
            "from": piece.as_ref().map(Passage::start16),
            "word": said,
            "size": scope.as_ref().filter(|_| !sizes.is_empty()).map(|s| size_name(s.size)),
            "sizes": sizes.into_iter().map(size_name).collect::<Vec<_>>(),
            "reading": scope.as_ref().map(|s| s.id),
            "notice": now.notice,
            "first_sound_ms": now.first_sound.map(|first| milliseconds(first.heard)),
            "first_sound_own_ms": now.first_sound.map(|first| milliseconds(first.ours)),
            "voice_in_memory": now.awake,
            "settings": *self.settings(),
        })
    }

    /// Runs one command, such as `{"do": "read", "text": "Hello"}`.
    pub fn run(&self, request: &Value) -> Value {
        let answer = self.answer(request);
        if !matches!(request["do"].as_str(), Some("state" | "wait" | "help")) {
            (self.changed)();
        }
        finish(answer)
    }

    pub fn stop(&self) {
        self.reader.stop();
    }

    /// Nothing on its way may start any more, just like after a stop.
    fn pause(&self) {
        self.reader.begin();
        self.reader.pause();
    }

    fn answer(&self, request: &Value) -> Result<Value, String> {
        let name = request["do"].as_str().ok_or("a command needs a \"do\"")?;
        let text = |name: &str| request[name].as_str().ok_or_else(|| format!("{name} is missing"));
        let done = Ok(Value::Null);
        match name {
            "state" => Ok(self.state()),
            "read" => self.read(request),
            "around" => self.around(request),
            "less" => self.resize(|_, now| now.checked_sub(1).ok_or("this is the smallest size".into())),
            "more" => self.resize(|all, now| Some(now + 1).filter(|n| *n < all.len()).ok_or("this is all there is".into())),
            "size" => {
                let name = text("name")?;
                self.resize(|all, _| all.iter().position(|s| size_name(*s) == name).ok_or(format!("{name} is not on offer here")))
            }
            "again" => {
                let mut scope = self.scope();
                let scope = scope.as_mut().ok_or("nothing has been read yet")?;
                scope.turn = self.reader.read_since(Instant::now(), scope.passage(scope.start), scope.start16(), Some(scope.turn))?;
                done
            }
            "pause" => {
                self.pause();
                done
            }
            "resume" => {
                self.reader.resume();
                done
            }
            "toggle" => {
                if self.reader.is_going() { self.pause() } else { self.reader.resume() }
                done
            }
            "stop" => {
                self.stop();
                done
            }
            "tell" => {
                self.reader.tell(text("text")?);
                done
            }
            "sample" => {
                // Nothing to go back to afterwards.
                *self.scope() = None;
                self.reader.read(Passage::all(SAMPLE), 0)?;
                done
            }
            "faster" | "slower" => {
                let by = if name == "faster" { 0.05 } else { -0.05 };
                self.change(|s| Ok(Settings { speed: (s.speed + by).clamp(SPEEDS.0, SPEEDS.1), ..s.clone() }.tidy()))
            }
            "set" => {
                let mut changes: Map<String, Value> = request.as_object().cloned().unwrap_or_default();
                changes.remove("do");
                if let (Some(Value::String(name)), Some(value)) = (changes.remove("name"), changes.remove("value")) {
                    changes.insert(name, value);
                }
                self.change(|s| s.with(&changes))
            }
            "say-as" => {
                let entry = Entry { word: text("word")?.trim().into(), say: text("say")?.trim().into() };
                if entry.word.is_empty() || entry.say.is_empty() {
                    return Err("both the word and how to say it are needed".into());
                }
                // The word as it was written before, when the user corrects that.
                let instead = request["instead"].as_str().unwrap_or(&entry.word).to_owned();
                self.change(|s| {
                    let mut new = s.clone();
                    let is_it = |e: &Entry| e.word.eq_ignore_ascii_case(&entry.word) || e.word.eq_ignore_ascii_case(&instead);
                    let at = new.own_words.iter().position(is_it).unwrap_or(new.own_words.len());
                    new.own_words.retain(|e| !is_it(e));
                    new.own_words.insert(at, entry.clone());
                    Ok(new)
                })
            }
            "forget" => {
                let word = text("word")?;
                self.change(|s| {
                    let mut new = s.clone();
                    new.own_words.retain(|e| !e.word.eq_ignore_ascii_case(word));
                    if new.own_words.len() == s.own_words.len() {
                        return Err(format!("{word} was not taught"));
                    }
                    Ok(new)
                })
            }
            "wait" => {
                let wanted = request["for"].as_str().unwrap_or("idle");
                let until = Instant::now() + Duration::from_secs_f64(request["seconds"].as_f64().unwrap_or(30.0).clamp(0.0, 3600.0));
                loop {
                    let status = self.reader.snapshot().status;
                    if json!(status) == wanted {
                        return Ok(self.state());
                    }
                    if Instant::now() > until {
                        return Err(format!("still {}", json!(status).as_str().unwrap_or("busy")));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            "help" => Ok(help()),
            _ => Err(format!("there is no command called {name}; try help")),
        }
    }

    /// Whether a reading is under way, paused ones included.
    pub fn is_busy(&self) -> bool {
        self.reader.snapshot().status != Status::Idle
    }
}

/// An answer the way every command gives it.
pub fn finish(answer: Result<Value, String>) -> Value {
    match answer {
        Ok(Value::Object(mut answer)) => {
            answer.entry("ok").or_insert(json!(true));
            Value::Object(answer)
        }
        Ok(_) => json!({ "ok": true }),
        Err(problem) => json!({ "ok": false, "error": problem }),
    }
}

/// `read "Hello"`, `set speed=1.5`: words from a terminal as a command.
pub fn parse(words: &[String]) -> Result<Value, String> {
    let (name, rest) = words.split_first().ok_or("which command? try help")?;
    let name = if matches!(name.as_str(), "--help" | "-h") { "help" } else { name };
    let (_, takes, _) = COMMANDS.iter().find(|c| c.0 == name).ok_or_else(|| format!("there is no command called {name}; try help"))?;
    let value = |text: &str| serde_json::from_str(text).ok().filter(|v: &Value| !v.is_object()).unwrap_or_else(|| json!(text));
    let mut out = Map::from_iter([("do".to_string(), json!(name))]);
    let mut places = takes.iter();
    for word in rest {
        match word.split_once('=') {
            Some((key, text)) if name == "set" || takes.contains(&key) => {
                out.insert(key.into(), value(text));
            }
            _ => {
                let place = places.next().ok_or_else(|| format!("{name} takes only {}", takes.join(", ")))?;
                let plain = matches!(*place, "text" | "word" | "say" | "name" | "size" | "path" | "for" | "what");
                out.insert(place.to_string(), if plain { json!(word) } else { value(word) });
            }
        }
    }
    Ok(Value::Object(out))
}

/// The folder for settings and the control socket.
pub fn folder() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    std::env::var_os("INFOTRANSFER_HOME").map_or_else(|| home.join("Library/Application Support/InfoTransfer 2"), PathBuf::from)
}

pub fn first_version() -> Option<PathBuf> {
    // A test home must never reach for the real one.
    if std::env::var_os("INFOTRANSFER_HOME").is_some() {
        return std::env::var_os("INFOTRANSFER_FIRST").map(PathBuf::from);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(home.join("Library/Application Support/InfoTransfer/settings.json")).filter(|p: &PathBuf| Path::exists(p))
}

/// With one digit after the point.
fn milliseconds(time: std::time::Duration) -> f64 {
    (time.as_secs_f64() * 1e4).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split('|').map(String::from).collect()
    }

    #[test]
    fn terminal_words_become_commands() {
        assert_eq!(parse(&words("read|5 = five")).unwrap(), json!({"do": "read", "text": "5 = five"}));
        assert_eq!(parse(&words("set|speed=1.5|begin=page")).unwrap(), json!({"do": "set", "speed": 1.5, "begin": "page"}));
        assert_eq!(parse(&words("say-as|PR|pull request")).unwrap(), json!({"do": "say-as", "word": "PR", "say": "pull request"}));
        assert_eq!(parse(&words("read-area|1|2|30|40")).unwrap()["height"], 40);
        assert!(parse(&words("raed|hello")).unwrap_err().contains("raed"));
        assert!(parse(&words("pause|now")).is_err());
    }

    fn core(name: &str) -> (Core, PathBuf) {
        let folder = std::env::temp_dir().join(format!("infotransfer-core-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let options = Options { folder: folder.clone(), voice: folder.clone(), first_version: None, silent: true };
        (Core::new(options, Arc::new(|| {})), folder)
    }

    #[test]
    fn a_disk_that_hangs_holds_no_key_up() {
        let (core, folder) = core("disk");
        std::fs::create_dir_all(&folder).unwrap();
        // Writing to a pipe waits until somebody reads from it.
        let pipe = folder.join("settings.new.json");
        assert!(std::process::Command::new("/usr/bin/mkfifo").arg(&pipe).status().unwrap().success());
        let (give, seen) = std::sync::mpsc::channel();
        std::thread::scope(|all| {
            all.spawn(|| core.run(&json!({"do": "set", "speed": 1.5})));
            all.spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                give.send(core.settings().speed)
            });
            let speed = seen.recv_timeout(Duration::from_secs(1));
            std::fs::read(&pipe).unwrap();
            assert_eq!(speed, Ok(1.5));
        });
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn settings_change_through_commands_and_stay() {
        let (core, folder) = core("set");
        assert_eq!(core.run(&json!({"do": "set", "speed": 1.5}))["settings"]["speed"], 1.5);
        assert_eq!(core.run(&json!({"do": "faster"}))["settings"]["speed"].as_f64().map(|v| (v * 100.0).round()), Some(155.0));
        core.run(&json!({"do": "say-as", "word": "PR", "say": "pull request"}));
        core.run(&json!({"do": "say-as", "word": "pr", "say": "public relations"}));
        assert_eq!(core.state()["settings"]["own_words"], json!([{"word": "pr", "say": "public relations"}]));
        core.run(&json!({"do": "say-as", "word": "Nguyen", "say": "win"}));
        // A corrected spelling stays in its place, and takes the place of a word that is the same.
        for word in ["PRs", "Nguyen"] {
            let answer = core.run(&json!({"do": "say-as", "word": word, "say": "pull requests", "instead": if word == "PRs" { "pr" } else { "PRs" }}));
            let list = answer["settings"]["own_words"].clone();
            assert_eq!(list[0], json!({"word": word, "say": "pull requests"}));
            assert_eq!(list.as_array().unwrap().len(), if word == "PRs" { 2 } else { 1 });
        }
        assert_eq!(core.run(&json!({"do": "forget", "word": "nothing"}))["ok"], false);
        assert_eq!(core.run(&json!({"do": "set", "colour": "red"}))["ok"], false);
        let (kept, told) = Store::new(&folder).load();
        assert_eq!((kept, told), (core.settings().clone(), None));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_change_that_cannot_be_saved_is_said_out_loud() {
        let (core, folder) = core("full");
        std::fs::write(&folder, b"a file where the folder should be").unwrap();
        assert_eq!(core.run(&json!({"do": "set", "speed": 1.5}))["ok"], false);
        assert!(core.state()["notice"].as_str().unwrap().contains("could not be saved"));
        assert_eq!(core.state()["settings"]["speed"], 1.5);
        std::fs::remove_file(folder).unwrap();
    }

    const PAGE: &str = "Spring\n\nIt was warm. The trees bloomed.\n\nSummer\n\nHot days came.";

    /// The sizes on offer, the size in use, and what it covers.
    fn scope_of(core: &Core) -> (Value, Value, String) {
        let state = core.state();
        let scope = core.scope();
        let scope = scope.as_ref().unwrap();
        (state["sizes"].clone(), state["size"].clone(), scope.passage(scope.start).as_str().into())
    }

    #[test]
    fn a_tap_on_a_paragraph_can_become_less_and_more() {
        let (core, _) = core("sizes");
        let all = json!(["word", "sentence", "paragraph", "section", "page"]);
        let reading = core.run(&json!({"do": "read", "text": "It was warm. The trees bloomed.", "at": 14, "size": "paragraph"}))["reading"].clone();
        assert_eq!(scope_of(&core), (all.clone(), json!("paragraph"), "It was warm. The trees bloomed.".into()));
        let page = json!({"do": "around", "reading": reading, "text": PAGE, "heads": [0, 41], "at": 8});
        assert_eq!(core.run(&page)["sizes"], all);
        for (step, size, text) in [
            ("less", "sentence", "It was warm."),
            ("less", "word", "It"),
            ("more", "sentence", "It was warm."),
            ("more", "paragraph", "It was warm. The trees bloomed."),
            ("more", "section", "Spring\n\nIt was warm. The trees bloomed."),
            ("more", "page", PAGE),
        ] {
            assert_eq!(core.run(&json!({ "do": step }))["size"], size);
            assert_eq!(scope_of(&core).2, text);
        }
        assert_eq!(core.run(&json!({"do": "more"}))["ok"], false);
        assert_eq!(core.run(&page)["late"], true, "a page is only taken once");
        core.run(&json!({"do": "stop"}));
        assert_eq!(core.run(&json!({"do": "less"}))["ok"], false);
    }

    #[test]
    fn a_page_that_belongs_to_a_stopped_reading_is_late_for_the_next_one() {
        let (core, _) = core("numbers");
        let read = json!({"do": "read", "text": "Summer", "size": "paragraph"});
        let first = core.run(&read)["reading"].clone();
        core.run(&json!({"do": "stop"}));
        let second = core.run(&read)["reading"].clone();
        let around = |reading: &Value| core.run(&json!({"do": "around", "reading": reading, "text": PAGE, "heads": [0, 41], "at": 41}));
        assert_eq!(around(&first)["late"], true);
        assert!(around(&second)["sizes"].is_array());
    }

    #[test]
    fn a_selection_only_grows_when_its_page_is_known() {
        let (core, _) = core("selection");
        let reading = core.run(&json!({"do": "read", "text": "warm. The"}))["reading"].clone();
        assert_eq!((core.state()["sizes"].clone(), core.state()["size"].clone()), (json!([]), Value::Null));
        assert_eq!(core.run(&json!({"do": "around", "reading": reading, "text": "something else"}))["ok"], false);
        core.run(&json!({"do": "around", "reading": reading, "text": PAGE, "heads": [0, 41]}));
        assert_eq!(scope_of(&core), (json!(["selection", "paragraph", "section", "page"]), json!("selection"), "warm. The".into()));
        core.run(&json!({"do": "size", "name": "section"}));
        assert_eq!(scope_of(&core).2, "Spring\n\nIt was warm. The trees bloomed.");
        core.run(&json!({"do": "size", "name": "selection"}));
        assert_eq!(scope_of(&core).2, "warm. The");
        assert_eq!(core.run(&json!({"do": "size", "name": "word"}))["ok"], false);
    }

    #[test]
    fn a_selection_that_is_a_whole_paragraph_is_called_one() {
        let (core, _) = core("exact");
        let reading = core.run(&json!({"do": "read", "text": "It was warm. The trees bloomed.\n"}))["reading"].clone();
        core.run(&json!({"do": "around", "reading": reading, "text": PAGE, "heads": [0, 41]}));
        assert_eq!(scope_of(&core), (json!(["word", "sentence", "paragraph", "section", "page"]), json!("paragraph"), "It was warm. The trees bloomed.".into()));
    }

    #[test]
    fn a_small_page_offers_only_what_differs() {
        let (core, _) = core("small");
        core.run(&json!({"do": "read", "text": "One sentence to try.", "size": "page", "whole": true}));
        assert_eq!(scope_of(&core).1, "sentence");
        core.run(&json!({"do": "read", "text": "No heading.\n\nHere at all.", "at": 15, "size": "section", "whole": true}));
        assert_eq!(scope_of(&core).1, "page");
        assert_eq!(core.scope().as_ref().unwrap().start, 13, "it starts where the user points");
        assert_eq!(core.run(&json!({"do": "read", "text": "x", "size": "chapter"}))["ok"], false);
    }

    #[test]
    fn a_stop_beats_a_change_of_size_that_is_under_way() {
        let folder = std::env::temp_dir().join(format!("infotransfer-core-race-{}", std::process::id()));
        let options = Options { folder, voice: "data".into(), first_version: None, silent: true };
        let core = Core::new(options, Arc::new(|| ()));
        let page = "The trees bloomed early this year, and nobody was ready for it. ".repeat(30);
        for delay in 0..20 {
            core.run(&json!({"do": "read", "text": page, "size": "sentence", "whole": true}));
            core.run(&json!({"do": "wait", "for": "reading"}));
            std::thread::scope(|all| {
                all.spawn(|| core.run(&json!({"do": "size", "name": "page"})));
                std::thread::sleep(Duration::from_micros(delay * 50));
                core.stop();
            });
            std::thread::sleep(Duration::from_millis(5));
            assert_eq!(core.state()["status"], "idle", "after {delay}");
        }
    }

    #[test]
    fn a_missing_voice_is_explained() {
        let (core, _) = core("voice");
        core.run(&json!({"do": "read", "text": "hello"}));
        let state = core.run(&json!({"do": "wait", "for": "idle", "seconds": 2}));
        assert!(state["notice"].as_str().unwrap().contains("voice is missing"), "{state}");
    }
}
