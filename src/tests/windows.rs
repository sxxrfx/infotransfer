//! The window program comes when there is something to show, and nothing waits for it.

use super::*;
use crate::mac::Wish;

fn window_program() -> i32 {
    state()["window_pid"].as_i64().unwrap_or(0) as i32
}

fn read_long() -> i32 {
    read(&LONG.repeat(5));
    until("the bar is up", || status() == "reading" && !shown().line.is_empty());
    window_program()
}

/// Waiting costs nothing: no window program, no voice, no sound, and nobody who wakes up.
#[test]
fn it_waits_alone_and_does_nothing() {
    on_a_mac(|| {
        open();
        assert!(is_at_rest());
        wait(5.0);
        assert_eq!(fibers::waiting_for_main(), 0);
        read_long();
        run("stop");
        wait(45.0);
        assert!(is_at_rest(), "{:#}", state());
        let before = fibers::wakes();
        wait(1800.0);
        assert!(fibers::wakes() - before < 5, "{} times in half an hour", fibers::wakes() - before);
    });
}

#[test]
fn the_window_program_stays_for_the_next_reading_and_then_goes() {
    on_a_mac(|| {
        open();
        let window = read_long();
        run("stop");
        wait(15.0);
        assert_eq!(read_long(), window);
        run("stop");
        wait(19.0);
        assert_eq!(window_program(), window);
        within(3.0, "it has ended", || window_program() == 0);
        wait(1.0);
        assert!(!is_running(window));
    });
}

#[test]
fn the_picture_in_the_menu_bar_can_stay() {
    on_a_mac(|| {
        open();
        ask(json!({ "do": "set", "menu_bar": true }));
        until("it is there", || shown().state["settings"]["menu_bar"] == true);
        wait(60.0);
        assert!(is_running(window_program()));
        ask(json!({ "do": "set", "menu_bar": false }));
        within(25.0, "it is gone", || window_program() == 0);
    });
}

#[test]
fn a_crashed_window_program_comes_back_and_the_voice_goes_on() {
    on_a_mac(|| {
        open();
        for _ in 0..3 {
            let window = read_long();
            let reading = state()["reading"].clone();
            fibers::end(window);
            until("the bar is back", || window_program() != window && !shown().line.is_empty());
            assert_eq!((status(), state()["reading"].clone()), ("reading".into(), reading));
        }
        // One that crashes again and again is left alone for a minute.
        fibers::end(window_program());
        wait(2.0);
        let count = mac(|m| m.started.len());
        wait(5.0);
        assert_eq!((status(), window_program(), mac(|m| m.started.len())), ("reading".into(), 0, count));
        let said = heard();
        assert!(said.windows(2).all(|two| two[1].at - two[0].at < 0.25 || two[1].word == "The"), "the voice never waits");
        run("stop");
        wait(60.0);
        read_long();
    });
}

#[test]
fn a_window_program_that_does_not_even_start_leaves_the_voice_alone() {
    on_a_mac(|| {
        open();
        mac(|m| m.has_no_window = true);
        read("One two three.");
        until("it reads", || status() == "reading");
        assert_eq!(heard_until_idle().split(' ').next_back(), Some("three."));
    });
}

#[test]
fn a_hanging_window_program_holds_nothing_up_and_is_replaced() {
    on_a_mac(|| {
        open();
        let old = read_long();
        fibers::stop(old, true);
        run("stop");
        assert_silent(0.5);
        // More than fits in the pipe to it.
        for _ in 0..200 {
            read(LONG);
        }
        let asked = fibers::now();
        within(1.0, "it reads", || crate::sim::ask(json!({ "do": "wait", "for": "reading", "seconds": 0 }))["ok"] == true);
        assert!(fibers::now() - asked < 300_000_000);
        // Opening the app again shows its settings.
        wish(Wish::Reopen);
        within(6.0, "the settings are open", || shown().id != old && shown().window.as_deref() == Some("settings"));
        assert_ne!(window_program(), old);
        within(4.0, "the old one is gone", || !is_running(old));
        assert_ne!(status(), "idle");
    });
}

#[test]
fn quitting_ends_every_window_program() {
    on_a_mac(|| {
        open();
        let old = read_long();
        fibers::stop(old, true);
        ask(json!({ "do": "show", "window": "settings" }));
        let new = window_program();
        assert_ne!(old, new);
        wish(Wish::Quit);
        until_ended();
        wait(0.3);
        assert!(!is_running(old) && !is_running(new));
    });
}

/// The first launch, and the sentence to practise with.
#[test]
fn the_welcome_comes_once() {
    on_a_mac(|| {
        open_app(json!({}));
        until("the welcome is open", || shown().window.as_deref() == Some("welcome"));
        ask(json!({ "do": "close" }));
        until("it is closed", || shown().window.is_none());
        run("quit");
        until_ended();
        wait(1.0);
        open_again();
        wait(2.0);
        assert_eq!((window_program(), state()["settings"]["welcomed"].clone()), (0, json!(true)));
    });
}

#[test]
fn the_practice_sentence_is_read_marked_and_measured() {
    on_a_mac(|| {
        open_app(json!({ "speed": 2.0 }));
        until("the welcome is open", || shown().window.as_deref() == Some("welcome"));
        let window = window_program();
        let mut own = App::new(part("AXWindow", frame(0.0, 0.0, 900.0, 600.0), vec![]), |_| false, "");
        own.id = window;
        mac(|m| m.apps.insert(0, Rc::new(own)));
        ask(json!({ "do": "key", "what": "tap", "pid": window }));
        until("it is read and marked", || status() == "reading" && !shown().mark.is_null());
        assert!(shown().state["practised"].is_null());
        within(9.0, "it is over", || shown().state["practised"].is_object());
        assert_eq!(words(), PRACTICE);
        let practised = shown().state["practised"].clone();
        let list = practised["words"].as_array().unwrap();
        let text: Vec<_> = list.iter().map(|w| w["text"].as_str().unwrap()).collect();
        assert_eq!(text.join(" "), PRACTICE);
        assert!(list.iter().all(|w| (number(&w["seconds"]) - 0.1).abs() < 0.01));
        assert_eq!(practised["first_sound_ms"], state()["first_sound_ms"]);
        read(LONG);
        until("another text is read", || status() == "reading");
        wait(1.0);
        assert!(shown().mark.is_null(), "words light up only in the text that is read");
    });
}

#[test]
fn settings_that_open_by_themselves_know_what_is_allowed() {
    on_a_mac(|| {
        open();
        read_long();
        assert_eq!(shown().state["may_see_screen"], false, "asking takes too long for the main thread");
        // A click on the picture in the menu bar opens them without asking the core.
        window_says(json!({ "do": "window", "name": "settings" }));
        until("it knows", || shown().state["may_see_screen"] == true);
        mac(|m| m.may_see_screen = false);
        allow_text(true);
        until("it knows", || shown().state["may_see_screen"] == false);
    });
}

#[test]
fn the_caption_follows_the_voice() {
    on_a_mac(|| {
        open();
        let text = format!("{LONG}.\n\nSummer is warm there again.");
        read(&text);
        until("the bar is up", || !shown().line.is_empty());
        let mut lines: Vec<Vec<String>> = vec![];
        while status() != "idle" {
            let (shown, now) = (shown(), heard().last().unwrap().word.clone());
            assert!(shown.line.len() <= 8 && shown.line.join(" ").len() <= 70, "{:?}", shown.line);
            let at = |word: &str| text.split_whitespace().position(|one| one == word);
            let lit = shown.line[shown.now as usize].clone();
            assert!(at(&lit) >= at(&now) || heard().last().unwrap().at * 1e9 + 1e8 > fibers::now() as f64 || !fibers::is_calm(), "{lit} at {now}, {} after {}", fibers::now(), heard().last().unwrap().at);
            if lines.last() != Some(&shown.line) {
                lines.push(shown.line);
            }
            wait(0.02);
        }
        assert_eq!(lines.concat().join(" "), text.replace("\n\n", " "));
        assert!(lines.contains(&"Summer is warm there again.".split(' ').map(String::from).collect()), "a line never holds two paragraphs");
    });
}

#[test]
fn the_speed_can_be_changed_in_the_window_one_after_the_other() {
    on_a_mac(|| {
        open();
        read_long();
        for speed in [1.1, 1.2, 1.3, 1.4, 1.5] {
            window_says(json!({ "do": "set", "speed": speed }));
        }
        until("the last one counts", || number(&state()["settings"]["speed"]) == 1.5);
        wait(0.5);
        assert_eq!((number(&shown().state["settings"]["speed"]), status()), (1.5, "reading".into()));
        window_says(json!({ "do": "toggle" }));
        until("it pauses", || status() == "paused");
        window_says(json!({ "do": "toggle" }));
        until("it goes on", || status() == "reading");
        window_says(json!({ "do": "stop" }));
        until("it stops", || status() == "idle");
    });
}

#[test]
fn the_core_does_all_that_the_window_can_ask_for() {
    on_a_mac(|| {
        open();
        let app = show_page("trees");
        mac(|m| m.copied.text = Some(LONG.into()));
        // These are news, and no answer is given; other tests show what they do.
        for command in contract::commands().filter(|c| !matches!(c["do"].as_str(), Some("window" | "hover" | "drawing" | "drew" | "lose"))) {
            point_at(&app, "trees");
            let mut command = command.clone();
            if matches!(command["do"].as_str(), Some("again" | "size")) {
                run("stop");
                run("key");
                until("there are sizes", || state()["sizes"].as_array().is_some_and(|all| !all.is_empty()));
            }
            if command["do"] == "key" {
                command["what"] = json!("tap");
            }
            let answer = ask(command.clone());
            assert_eq!(answer["ok"], true, "{command}: {answer}");
        }
        until_ended();
        let kept: Value = serde_json::from_slice(&disk::read(crate::command::folder().join("settings.json")).unwrap()).unwrap();
        for (name, value) in contract::commands().filter(|c| c["do"] == "set").flat_map(|c| c.as_object().unwrap()).filter(|(name, _)| *name != "do") {
            assert_eq!(&kept[name], value, "{name}");
        }
    });
}

#[test]
fn opening_at_login_is_what_macos_says_it_is() {
    on_a_mac(|| {
        open();
        ask(json!({ "do": "show" }));
        until("it is known", || shown().state["login"] == false);
        assert_eq!(ask(json!({ "do": "login", "on": true }))["on"], true);
        until("it is shown", || shown().state["login"] == true);
        mac(|m| m.refuses_login = true);
        assert_eq!(ask(json!({ "do": "login", "on": false }))["on"], true);
        assert!(state()["notice"].as_str().unwrap().contains("did not allow"));
        assert_eq!(shown().state["login"], true);
    });
}

#[test]
fn the_right_list_opens_in_system_settings() {
    on_a_mac(|| {
        open();
        for (what, first, pane) in [("text", "ask for text", "Privacy_Accessibility"), ("screen", "ask for the screen", "Privacy_ScreenCapture")] {
            mac(|m| m.opened.clear());
            assert_eq!(ask(json!({ "do": "allow", "what": what }))["ok"], true);
            let opened = mac(|m| m.opened.clone());
            assert!(opened[0] == first && opened[1].ends_with(pane), "{opened:?}");
        }
        assert_eq!(ask(json!({ "do": "allow", "what": "camera" }))["ok"], false);
    });
}

#[test]
fn driving_other_apps_is_a_child_that_ends_with_the_app() {
    on_a_mac(|| {
        open();
        assert!(ask(json!({ "do": "drive" }))["error"].as_str().unwrap().contains("not installed"));
        disk::write("/opt/homebrew/bin/cua-driver", "").unwrap();
        let driver = || mac(|m| m.started.iter().rfind(|s| s.1 == "cua-driver").map(|s| s.0)).unwrap();
        assert!(ask(json!({ "do": "drive" }))["socket"].as_str().unwrap().ends_with("drive.sock"));
        let first = driver();
        assert_eq!((state()["drive"].clone(), is_running(first)), (json!(true), true));
        ask(json!({ "do": "drive" }));
        assert_eq!(driver(), first, "one is enough");
        ask(json!({ "do": "drive", "on": "off" }));
        assert_eq!((state()["drive"].clone(), is_running(first)), (json!(false), false));
        ask(json!({ "do": "drive" }));
        run("quit");
        until_ended();
        assert!(!is_running(driver()));
    });
}
