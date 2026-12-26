//! What the user chose. Saving never leaves a moment where a good copy is missing.

use crate::page::Size;
use crate::speaker::Way;
use crate::text::Entry;
use crate::world::fs::{self, File};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Key {
    #[default]
    Option,
    Fn,
}

/// Writes 1.3 as 1.3; a direct conversion would make it 1.2999999523162842.
fn plain<S: serde::Serializer>(value: &f32, out: S) -> Result<S::Ok, S::Error> {
    out.serialize_f64((f64::from(*value) * 100.0).round() / 100.0)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub key: Key,
    /// How much a tap reads when nothing is selected.
    pub begin: Size,
    #[serde(serialize_with = "plain")]
    pub speed: f32,
    /// Seconds of silence added between paragraphs.
    #[serde(serialize_with = "plain")]
    pub silence: f32,
    pub softer: bool,
    pub own_words: Vec<Entry>,
    pub welcomed: bool,
    /// Show the picture in the menu bar all the time, not only while reading.
    pub menu_bar: bool,
    /// Anything a newer version wrote is kept as it is.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            key: Key::Option,
            begin: Size::Paragraph,
            speed: 1.25,
            silence: 0.5,
            softer: true,
            own_words: vec![],
            welcomed: false,
            menu_bar: false,
            other: Map::new(),
        }
    }
}

pub const SPEEDS: (f32, f32) = (0.75, 2.0);

impl Settings {
    pub fn way(&self) -> Way<'_> {
        Way { speed: self.speed, softer: self.softer, own_words: &self.own_words }
    }

    pub fn tidy(mut self) -> Self {
        let within = |v: f32, low: f32, high: f32, usual: f32| if v.is_finite() { v.clamp(low, high) } else { usual };
        self.speed = (within(self.speed, SPEEDS.0, SPEEDS.1, 1.25) * 20.0).round() / 20.0;
        self.silence = (within(self.silence, 0.0, 2.0, 0.5) * 10.0).round() / 10.0;
        self.own_words.retain(|e| !e.word.trim().is_empty() && !e.say.trim().is_empty());
        self
    }

    /// A copy with some values replaced; says plainly what is wrong with bad ones.
    pub fn with(&self, changes: &Map<String, Value>) -> Result<Self, String> {
        let Value::Object(mut all) = serde_json::to_value(self).map_err(|e| e.to_string())? else {
            return Err("settings are not a list of names and values".into());
        };
        for (name, value) in changes {
            if !all.contains_key(name) {
                return Err(format!("there is no setting called {name}"));
            }
            all.insert(name.clone(), value.clone());
        }
        let new: Settings = serde_json::from_value(Value::Object(all)).map_err(|e| e.to_string())?;
        Ok(new.tidy())
    }
}

pub struct Store {
    folder: PathBuf,
}

impl Store {
    pub fn new(folder: &Path) -> Self {
        Store { folder: folder.to_path_buf() }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// The settings, and a sentence for the user if something had to be repaired.
    pub fn load(&self) -> (Settings, Option<&'static str>) {
        let read = |name: &str| fs::read(self.path(name)).map(|bytes| serde_json::from_slice::<Settings>(&bytes).ok());
        let backup = || read("settings.backup.json").ok().flatten();
        match read("settings.json") {
            Ok(Some(settings)) => (settings.tidy(), None),
            Ok(None) => {
                // Keep the damaged file: it may still hold something to rescue.
                let _ = fs::copy(self.path("settings.json"), self.path("settings.damaged.json"));
                match backup() {
                    Some(settings) => (settings.tidy(), Some("Your settings file was damaged, so the last good copy is in use.")),
                    None => (Settings::default(), Some("Your settings file was damaged, so settings are back to normal. The old file is kept.")),
                }
            }
            Err(e) => match backup() {
                Some(settings) if e.kind() == io::ErrorKind::NotFound => (settings.tidy(), Some("Your settings file was missing, so the last good copy is in use.")),
                None if e.kind() == io::ErrorKind::NotFound => (Settings::default(), None),
                Some(settings) => (settings.tidy(), Some("Your settings file could not be opened, so the last good copy is in use.")),
                None => (Settings::default(), Some("Your settings file could not be opened, so settings are back to normal. The old file is kept.")),
            },
        }
    }

    /// Writes the copy first and then the file itself, each beside the old one
    /// and then swapped, so that one of the two is good at any moment.
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let bytes = serde_json::to_vec_pretty(settings)?;
        let main = self.path("settings.json");
        if fs::read(&main).is_err_and(|e| e.kind() != io::ErrorKind::NotFound) {
            fs::rename(&main, self.path("settings.damaged.json"))?;
        }
        for name in ["settings.backup", "settings"] {
            let new = self.path(&format!("{name}.new.json"));
            write_through(&new, &bytes)?;
            fs::rename(new, self.path(&format!("{name}.json")))?;
        }
        File::open(&self.folder)?.sync_all()
    }

    /// Settings from the first InfoTransfer, read once and never written.
    pub fn from_first_version(path: &Path) -> Option<Settings> {
        let old: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        let speech = &old["speech"];
        let sound = &speech["sound"];
        let usual = Settings::default();
        let own_words = speech["dictionary"].as_array().into_iter().flatten().filter_map(|entry| {
            Some(Entry { word: entry["word"].as_str()?.into(), say: entry["replacement"].as_str()?.into() })
        });
        let settings = Settings {
            key: if old["activation_key"] == "fn" { Key::Fn } else { Key::Option },
            speed: speech["speed"].as_f64().map_or(usual.speed, |v| v as f32),
            silence: sound["paragraph_pause_ms"].as_f64().map_or(usual.silence, |v| v as f32 / 1000.0),
            softer: sound["tone"].as_str().is_none_or(|t| t == "Soft"),
            own_words: own_words.collect(),
            ..usual
        };
        Some(settings.tidy())
    }
}

fn write_through(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
