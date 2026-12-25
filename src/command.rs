//! The one set of commands. The windows, the key and the command line all use it.

use crate::player::{Queue, Speakers};
use crate::reader::{Reader, Status, Timing};
use crate::settings::{SPEEDS, Settings, Store};
use crate::speaker::Heart;
use crate::text::Entry;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Name, what it takes, what it does.
const COMMANDS: &[(&str, &[&str], &str)] = &[
    ("state", &[], "What is happening now, and every setting"),
    ("read", &["text"], "Read a text aloud; - takes it from standard input"),
    ("read-selection", &["pid"], "Read what is selected in the front app, or in the app with this process number"),
    ("read-clipboard", &[], "Read what was copied"),
    ("read-point", &["x", "y"], "Read the paragraph at a place on the screen"),
    ("read-area", &["x", "y", "width", "height"], "Read the text in a part of the screen, pictures included"),
    ("sections", &["pid"], "List the sections of the front window"),
    ("read-section", &["number"], "Read one section from the last list"),
    ("pause", &[], "Pause"),
    ("resume", &[], "Go on"),
    ("stop", &[], "Stop"),
    ("faster", &[], "Read a little faster"),
    ("slower", &[], "Read a little slower"),
    ("sample", &[], "Hear the voice as it is set now"),
    ("set", &["name", "value"], "Change settings, for example: set speed=1.5 mode=pick"),
    ("say-as", &["word", "say"], "Teach a word"),
    ("forget", &["word"], "Forget a taught word"),
    ("key", &["what"], "Act as the reading key: down, up or tap"),
    ("show", &["window", "step"], "Open welcome or settings"),
    ("close", &[], "Close the open window"),
    ("press", &["name"], "Press a button or choice in the open window by its name"),
    ("screenshot", &["path", "window"], "Save a picture of the open window or the caption"),
    ("drive", &["on"], "Start or stop cua-driver, for clicking in other apps"),
    ("wait", &["for", "seconds"], "Wait until it is idle, reading or paused"),
    ("quit", &[], "Quit"),
    ("help", &[], "This list"),
];

const SAMPLE: &str = "This is how fast I will read to you.\n\nAnd that was the silence between two paragraphs.";

pub type Native = Box<dyn Fn(&Value) -> Value + Send + Sync>;
/// Called whenever the windows should look again.
pub type Changed = Arc<dyn Fn() + Send + Sync>;

pub struct Core {
    pub reader: Reader,
    store: Store,
    settings: Mutex<Settings>,
    native: Native,
    changed: Changed,
}

pub struct Options {
    pub folder: PathBuf,
    /// Where `voice.bin` and `words.bin` are.
    pub voice: PathBuf,
    /// Settings of the first version, copied once when there are none yet.
    pub first_version: Option<PathBuf>,
    pub silent: bool,
}

impl Core {
    pub fn new(options: Options, native: Native, changed: Changed) -> Self {
        let store = Store::new(&options.folder);
        let (mut settings, repaired) = store.load();
        let fresh = settings == Settings::default() && !options.folder.join("settings.json").exists();
        if fresh && let Some(old) = options.first_version.as_deref().and_then(Store::from_first_version) {
            settings = old;
        }
        let queue = Arc::new(Queue::new(options.silent));
        let reader = Reader::new(
            Box::new(Heart::new(options.voice)),
            Box::new(Speakers::default()),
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
        Core { reader, store, settings: Mutex::new(settings), native, changed }
    }

    fn settings(&self) -> MutexGuard<'_, Settings> {
        self.settings.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, edit: impl FnOnce(&Settings) -> Result<Settings, String>) -> Result<Value, String> {
        let mut settings = self.settings();
        let new = edit(&settings)?;
        if new != *settings {
            // The change counts at once, even if the disk is full.
            *settings = new.clone();
            self.reader.set(new.clone());
            if let Err(problem) = self.store.save(&new) {
                self.reader.tell("This change could not be saved, so it will be lost when InfoTransfer closes.");
                return Err(format!("not saved: {problem}"));
            }
        }
        Ok(json!({ "settings": new }))
    }

    /// Everything the core knows.
    pub fn state(&self) -> Value {
        let now = self.reader.snapshot();
        let said = now.text.as_deref().zip(now.word.clone()).map(|(text, word)| {
            let units: Vec<u16> = text.encode_utf16().skip(word.start).take(word.len()).collect();
            json!({ "from": word.start, "to": word.end, "text": String::from_utf16_lossy(&units) })
        });
        json!({
            "ok": true,
            "status": now.status,
            "text": now.text.as_deref(),
            "word": said,
            "notice": now.notice,
            "first_sound_ms": now.first_sound.map(|d| (d.as_secs_f64() * 1e4).round() / 10.0),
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
        match answer {
            Ok(Value::Object(mut answer)) => {
                answer.entry("ok").or_insert(json!(true));
                Value::Object(answer)
            }
            Ok(_) => json!({ "ok": true }),
            Err(problem) => json!({ "ok": false, "error": problem }),
        }
    }

    fn answer(&self, request: &Value) -> Result<Value, String> {
        let name = request["do"].as_str().ok_or("a command needs a \"do\"")?;
        let text = |name: &str| request[name].as_str().ok_or_else(|| format!("{name} is missing"));
        let done = Ok(Value::Null);
        match name {
            "state" => {
                let mut state = self.state();
                if let (Value::Object(all), Value::Object(more)) = (&mut state, (self.native)(request)) {
                    all.extend(more);
                }
                Ok(state)
            }
            "read" => {
                if request["request"].as_u64().is_some_and(|number| !self.reader.is_current(number)) {
                    return Ok(json!({ "late": true }));
                }
                let text = text("text")?;
                if request["tap"] == true { self.reader.tap(text)? } else { self.reader.read(text)? }
                done
            }
            "pause" => {
                self.reader.pause();
                done
            }
            "resume" => {
                self.reader.resume();
                done
            }
            "toggle" => {
                self.reader.toggle();
                done
            }
            "stop" => {
                self.reader.stop();
                // The screen may still be waiting for a choice.
                (self.native)(request);
                done
            }
            "tell" => {
                self.reader.tell(text("text")?);
                done
            }
            "sample" => {
                self.reader.tap(SAMPLE)?;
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
                self.change(|s| {
                    let mut new = s.clone();
                    match new.own_words.iter_mut().find(|e| e.word.eq_ignore_ascii_case(&entry.word)) {
                        Some(old) => *old = entry,
                        None => new.own_words.push(entry),
                    }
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
            "help" => Ok(json!({ "commands": COMMANDS.iter().map(|(n, a, w)| json!({ "do": n, "takes": a, "what": w })).collect::<Vec<_>>() })),
            name if COMMANDS.iter().any(|c| c.0 == name) => match (self.native)(request) {
                answer if answer["ok"] == false => Err(answer["error"].as_str().unwrap_or("that did not work").into()),
                answer => Ok(answer),
            },
            _ => Err(format!("there is no command called {name}; try help")),
        }
    }

    /// Whether a reading is under way, paused ones included.
    pub fn is_busy(&self) -> bool {
        self.reader.snapshot().status != Status::Idle
    }
}

/// `read "Hello"`, `set speed=1.5`: words from a terminal as a command.
pub fn parse(words: &[String]) -> Result<Value, String> {
    let (name, rest) = words.split_first().ok_or("which command? try help")?;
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
                let plain = matches!(*place, "text" | "word" | "say" | "name" | "path" | "for" | "what");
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

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split('|').map(String::from).collect()
    }

    #[test]
    fn terminal_words_become_commands() {
        assert_eq!(parse(&words("read|5 = five")).unwrap(), json!({"do": "read", "text": "5 = five"}));
        assert_eq!(parse(&words("set|speed=1.5|mode=pick")).unwrap(), json!({"do": "set", "speed": 1.5, "mode": "pick"}));
        assert_eq!(parse(&words("say-as|PR|pull request")).unwrap(), json!({"do": "say-as", "word": "PR", "say": "pull request"}));
        assert_eq!(parse(&words("read-area|1|2|30|40")).unwrap()["height"], 40);
        assert!(parse(&words("raed|hello")).unwrap_err().contains("raed"));
        assert!(parse(&words("pause|now")).is_err());
    }

    fn core(name: &str) -> (Core, PathBuf) {
        let folder = std::env::temp_dir().join(format!("infotransfer-core-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let options = Options { folder: folder.clone(), voice: folder.clone(), first_version: None, silent: true };
        (Core::new(options, Box::new(|_| json!({ "ok": true })), Arc::new(|| {})), folder)
    }

    #[test]
    fn settings_change_through_commands_and_stay() {
        let (core, folder) = core("set");
        assert_eq!(core.run(&json!({"do": "set", "speed": 1.5}))["settings"]["speed"], 1.5);
        assert_eq!(core.run(&json!({"do": "faster"}))["settings"]["speed"].as_f64().map(|v| (v * 100.0).round()), Some(155.0));
        core.run(&json!({"do": "say-as", "word": "PR", "say": "pull request"}));
        core.run(&json!({"do": "say-as", "word": "pr", "say": "public relations"}));
        assert_eq!(core.state()["settings"]["own_words"], json!([{"word": "pr", "say": "public relations"}]));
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

    #[test]
    fn a_missing_voice_is_explained() {
        let (core, _) = core("voice");
        core.run(&json!({"do": "read", "text": "hello"}));
        let state = core.run(&json!({"do": "wait", "for": "idle", "seconds": 2}));
        assert!(state["notice"].as_str().unwrap().contains("voice is missing"), "{state}");
    }
}
