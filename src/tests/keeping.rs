//! What the user chose stays, whatever happens to the disk.

use super::*;
use crate::command::folder;
use crate::page::Size;
use crate::settings::{Key, Settings, Store};
use crate::text::Entry;

fn with_speed(speed: f32) -> Settings {
    Settings { speed, own_words: vec![Entry { word: "PR".into(), say: "pull request".into() }], ..Default::default() }
}

fn file(name: &str) -> Option<String> {
    disk::read(folder().join(name)).ok().map(|bytes| String::from_utf8_lossy(&bytes).into())
}

fn write(name: &str, bytes: &[u8]) {
    disk::write(folder().join(name), bytes).unwrap();
}

#[test]
fn a_change_counts_at_once_and_is_there_after_the_next_start() {
    on_a_mac(|| {
        open_app(json!({ "welcomed": true }));
        assert_eq!(ask(json!({ "do": "set", "speed": 1.5, "begin": "page" }))["settings"]["speed"], 1.5);
        assert_eq!(number(&run("faster")["settings"]["speed"]), 1.55);
        assert_eq!(ask(json!({ "do": "set", "name": "silence", "value": 0.7 }))["ok"], true);
        let before = state()["settings"].clone();
        run("quit");
        until_ended();
        open_again();
        assert_eq!((state()["settings"].clone(), state()["notice"].clone()), (before, Value::Null));
    });
}

#[test]
fn own_words_are_taught_corrected_and_forgotten() {
    on_a_mac(|| {
        open();
        let teach = |word: &str, say: &str, instead: Option<&str>| {
            let answer = ask(json!({ "do": "say-as", "word": word, "say": say, "instead": instead }));
            let list = answer["settings"]["own_words"].as_array().cloned().unwrap_or_default();
            list.iter().map(|e| format!("{}={}", e["word"].as_str().unwrap(), e["say"].as_str().unwrap())).collect::<Vec<_>>().join(", ")
        };
        assert_eq!(teach("PR", "pull request", None), "PR=pull request");
        assert_eq!(teach(" pr ", "public relations", None), "pr=public relations");
        assert_eq!(teach("Nguyen", "win", None), "pr=public relations, Nguyen=win");
        assert_eq!(teach("PRs", "pull requests", Some("pr")), "PRs=pull requests, Nguyen=win", "a corrected spelling stays in its place");
        assert_eq!(teach("Nguyen", "win", Some("PRs")), "Nguyen=win", "and takes the place of a word that is the same");
        assert_eq!(teach("", "win", None), "");
        assert!(state()["error"].is_null());
        read("Hello Nguyen");
        until("it reads", || status() == "reading");
        heard_until_idle();
        assert_eq!(words(), "Hello win");
        assert_eq!(ask(json!({ "do": "forget", "word": "nothing" }))["ok"], false);
        assert_eq!(ask(json!({ "do": "forget", "word": "nguyen" }))["settings"]["own_words"], json!([]));
    });
}

#[test]
fn bad_values_are_refused_or_brought_into_range() {
    let change = |change: Value| Settings::default().with(change.as_object().unwrap());
    for (given, kept) in [(9.0, 2.0), (0.1, 0.75), (1.33, 1.35)] {
        assert_eq!(change(json!({ "speed": given })).unwrap().speed, kept);
    }
    assert_eq!(change(json!({ "silence": 9 })).unwrap().silence, 2.0);
    assert_eq!(change(json!({ "begin": "page" })).unwrap().begin, Size::Page);
    assert!(change(json!({ "sped": 1 })).unwrap_err().contains("sped"));
    for bad in [json!({ "speed": "fast" }), json!({ "begin": "chapter" }), json!({ "key": "shift" })] {
        assert!(change(bad).is_err());
    }
    assert_eq!(serde_json::to_value(with_speed(1.3)).unwrap()["speed"], 1.3, "and not 1.2999999523162842");
}

#[test]
fn a_damaged_or_missing_file_falls_back_to_the_last_good_copy() {
    on_a_mac(|| {
        let store = Store::new(&folder());
        assert_eq!(store.load(), (Settings::default(), None));
        store.save(&with_speed(1.5)).unwrap();
        for damage in [&b"{\"speed\": 1."[..], b"", b"\0\0\0\0", b"[1,2]"] {
            write("settings.json", damage);
            let (settings, told) = store.load();
            assert_eq!((settings, told.is_some()), (with_speed(1.5), true));
            assert_eq!(file("settings.damaged.json").unwrap().as_bytes(), damage, "it may still hold something to rescue");
        }
        store.save(&with_speed(2.0)).unwrap();
        disk::remove_file(folder().join("settings.json")).unwrap();
        assert_eq!(store.load().0, with_speed(2.0), "the copy has the last change too");
        disk::remove_file(folder().join("settings.backup.json")).unwrap();
        write("settings.json", b"{");
        assert_eq!(store.load().0, Settings::default());
        // The user hears about it.
        open_again();
        assert!(state()["notice"].as_str().unwrap().contains("damaged"));
    });
}

#[test]
fn a_file_that_cannot_be_opened_is_kept() {
    on_a_mac(|| {
        let store = Store::new(&folder());
        store.save(&with_speed(1.5)).unwrap();
        let path = folder().join("settings.json");
        mac(|m| m.disk.shut.insert(path));
        assert_eq!(store.load().0, with_speed(1.5));
        store.save(&Settings::default()).unwrap();
        mac(|m| m.disk.shut.clear());
        assert_eq!(serde_json::from_str::<Settings>(&file("settings.damaged.json").unwrap()).unwrap(), with_speed(1.5));
        assert_eq!(store.load(), (Settings::default(), None));
    });
}

#[test]
fn a_change_that_cannot_be_saved_is_said_and_counts_until_the_end() {
    on_a_mac(|| {
        open();
        mac(|m| m.disk.is_full = true);
        assert_eq!(ask(json!({ "do": "set", "speed": 1.5 }))["ok"], false);
        assert!(state()["notice"].as_str().unwrap().contains("could not be saved"));
        assert_eq!(state()["settings"]["speed"], 1.5);
        mac(|m| m.disk.is_full = false);
        assert_eq!(number(&serde_json::from_str::<Value>(&file("settings.json").unwrap()).unwrap()["speed"]), 1.0, "the old file is whole");
        run("quit");
        until_ended();
        open_again();
        assert_eq!(number(&state()["settings"]["speed"]), 1.0);
    });
}

/// The user's settings are good after a power cut at any moment: the old ones or the new ones, never none.
#[test]
fn a_power_cut_at_any_step_leaves_good_settings() {
    for step in 1..16 {
        for seed in 0..40 {
            once(seed, 0, || {
                let store = Store::new(&folder());
                store.save(&with_speed(1.5)).unwrap();
                mac(|m| m.disk.steps = Some(step));
                fibers::spawn(APP, || {
                    let store = Store::new(&folder());
                    [1.75, 2.0].iter().for_each(|speed| _ = store.save(&with_speed(*speed)));
                });
                wait(1.0);
                mac(|m| m.disk.cut_power());
                let (settings, _) = store.load();
                assert!([1.5, 1.75, 2.0].contains(&settings.speed) && settings == with_speed(settings.speed), "after step {step}: {settings:?}");
                store.save(&with_speed(1.0)).unwrap();
                assert_eq!(store.load(), (with_speed(1.0), None), "what is left over does not disturb the next change");
            });
        }
    }
}

/// Another speed is written to the disk, and the user's keys must not wait for that.
#[test]
fn a_disk_that_hangs_holds_no_key_up() {
    on_a_mac(|| {
        open();
        show_editor(LONG, LONG);
        tap();
        until_word("bridge");
        mac(|m| m.disk.slow = 5_000_000_000);
        key_down();
        wait(0.1);
        assert!(press(126, crate::mac::OPTION));
        key_up();
        until("it counts at once", || number(&state()["settings"]["speed"]) == 1.05);
        assert!(escape());
        assert_silent(0.5);
        tap();
        until("it reads", || status() == "reading");
        mac(|m| m.disk.slow = 0);
    });
}

#[test]
fn values_from_a_newer_version_survive() {
    on_a_mac(|| {
        open_app(json!({ "welcomed": true, "speed": 1.5, "later": { "a": 1 } }));
        run("faster");
        assert!(file("settings.json").unwrap().contains("later"));
    });
}

#[test]
fn the_first_version_is_read_once_and_left_alone() {
    on_a_mac(|| {
        let old = r#"{"speech":{"speed":1.5,"sound":{"paragraph_pause_ms":700,"tone":"Warm"},"dictionary":[{"word":"repo","replacement":"repository","match_case":false}]},"activation_key":"fn"}"#;
        let path = folder().with_file_name("InfoTransfer").join("settings.json");
        disk::write(&path, old).unwrap();
        open_again();
        let settings: Settings = serde_json::from_value(state()["settings"].clone()).unwrap();
        assert_eq!((settings.speed, settings.silence, settings.softer, settings.key), (1.5, 0.7, false, Key::Fn));
        assert_eq!(settings.own_words, [Entry { word: "repo".into(), say: "repository".into() }]);
        run("slower");
        run("quit");
        until_ended();
        disk::write(&path, "{}").unwrap();
        open_again();
        assert_eq!(number(&state()["settings"]["speed"]), 1.45, "only once");
        assert_eq!(disk::read(&path).unwrap(), b"{}");
    });
}
