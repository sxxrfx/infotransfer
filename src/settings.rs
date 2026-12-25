//! What the user chose. Saving never leaves a moment where a good copy is missing.

use crate::page::Size;
use crate::text::Entry;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs::{self, File};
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

    /// Writes the new file beside the old one, makes sure the old one has a
    /// backup, and only then swaps them.
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let bytes = serde_json::to_vec_pretty(settings)?;
        let (main, new) = (self.path("settings.json"), self.path("settings.new.json"));
        write_through(&new, &bytes)?;
        match fs::read(&main) {
            Ok(old) if serde_json::from_slice::<Settings>(&old).is_ok() => {
                let copy = self.path("settings.backup.new.json");
                write_through(&copy, &old)?;
                fs::rename(copy, self.path("settings.backup.json"))?;
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => fs::rename(&main, self.path("settings.damaged.json"))?,
            _ => {}
        }
        fs::rename(new, main)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("infotransfer-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        path
    }

    fn with_speed(speed: f32) -> Settings {
        Settings { speed, own_words: vec![Entry { word: "PR".into(), say: "pull request".into() }], ..Default::default() }
    }

    #[test]
    fn settings_come_back_after_saving() {
        let folder = folder("save");
        let store = Store::new(&folder);
        assert_eq!(store.load(), (Settings::default(), None));
        store.save(&with_speed(1.5)).unwrap();
        assert_eq!(store.load(), (with_speed(1.5), None));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_damaged_or_missing_file_falls_back_to_the_last_good_copy() {
        let folder = folder("damaged");
        let store = Store::new(&folder);
        store.save(&with_speed(1.5)).unwrap();
        store.save(&with_speed(1.75)).unwrap();
        for damage in [&b"{\"speed\": 1."[..], b"", b"\0\0\0\0", b"[1,2]"] {
            fs::write(folder.join("settings.json"), damage).unwrap();
            let (settings, told) = store.load();
            assert_eq!(settings, with_speed(1.5));
            assert!(told.is_some());
            assert_eq!(fs::read(folder.join("settings.damaged.json")).unwrap(), damage);
        }
        // Saving over a damaged file must not replace the good backup with it.
        store.save(&with_speed(2.0)).unwrap();
        fs::remove_file(folder.join("settings.json")).unwrap();
        assert_eq!(store.load().0, with_speed(1.5));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn nothing_is_overwritten_when_the_backup_cannot_be_made() {
        let folder = folder("backup");
        let store = Store::new(&folder);
        store.save(&with_speed(1.5)).unwrap();
        fs::create_dir_all(folder.join("settings.backup.new.json")).unwrap();
        assert!(store.save(&with_speed(2.0)).is_err());
        assert_eq!(store.load(), (with_speed(1.5), None));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_opened_is_kept() {
        let folder = folder("closed");
        let store = Store::new(&folder);
        store.save(&with_speed(1.5)).unwrap();
        let shut = |name: &str, mode| fs::set_permissions(folder.join(name), Permissions::from_mode(mode)).unwrap();
        shut("settings.json", 0o000);
        assert_eq!(store.load().0, Settings::default());
        store.save(&Settings::default()).unwrap();
        shut("settings.damaged.json", 0o600);
        let kept: Settings = serde_json::from_slice(&fs::read(folder.join("settings.damaged.json")).unwrap()).unwrap();
        assert_eq!(kept, with_speed(1.5));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_save_cut_short_at_any_step_leaves_good_settings() {
        let folder = folder("cut");
        let store = Store::new(&folder);
        store.save(&with_speed(1.5)).unwrap();
        for leftover in ["settings.new.json", "settings.backup.new.json"] {
            fs::write(folder.join(leftover), b"{\"spe").unwrap();
            assert_eq!(store.load(), (with_speed(1.5), None));
        }
        store.save(&with_speed(1.75)).unwrap();
        assert_eq!(store.load(), (with_speed(1.75), None));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn bad_values_are_refused_or_brought_into_range() {
        let change = |text: &str| Settings::default().with(serde_json::from_str::<Value>(text).unwrap().as_object().unwrap());
        assert_eq!(change(r#"{"speed": 9}"#).unwrap().speed, 2.0);
        assert!(change(r#"{"speed": "fast"}"#).is_err());
        assert!(change(r#"{"sped": 1}"#).unwrap_err().contains("sped"));
        assert_eq!(change(r#"{"begin": "page"}"#).unwrap().begin, Size::Page);
        assert!(change(r#"{"begin": "chapter"}"#).is_err());
    }

    #[test]
    fn unknown_values_from_a_newer_version_survive() {
        let folder = folder("newer");
        let store = Store::new(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("settings.json"), r#"{"speed":1.5,"later":{"a":1}}"#).unwrap();
        let (settings, _) = store.load();
        store.save(&settings).unwrap();
        assert!(fs::read_to_string(folder.join("settings.json")).unwrap().contains("later"));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_first_version_is_read_and_left_alone() {
        let folder = folder("first");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("old.json");
        let old = r#"{"speech":{"speed":1.5,"sound":{"paragraph_pause_ms":700,"tone":"Warm"},"dictionary":[{"word":"repo","replacement":"repository","match_case":false}]},"activation_key":"fn"}"#;
        fs::write(&path, old).unwrap();
        let settings = Store::from_first_version(&path).unwrap();
        assert_eq!((settings.speed, settings.silence, settings.softer, settings.key), (1.5, 0.7, false, Key::Fn));
        assert_eq!(settings.own_words, [Entry { word: "repo".into(), say: "repository".into() }]);
        assert_eq!(fs::read_to_string(&path).unwrap(), old);
        assert_eq!(Store::from_first_version(&folder.join("none.json")), None);
        fs::remove_dir_all(folder).unwrap();
    }
}
