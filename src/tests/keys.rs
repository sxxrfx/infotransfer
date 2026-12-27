//! The reading key, Escape and the arrows, as macOS reports them.

use super::*;
use crate::mac::{COMMAND, Event, FLAGS, FN, KEY_DOWN, KEY_UP, MOUSE_DOWN, OPTION, SHIFT};

const LESS: i64 = 123;
const MORE: i64 = 124;
const SLOWER: i64 = 125;
const FASTER: i64 = 126;
const LETTER: i64 = 0;

fn speed() -> f64 {
    number(&state()["settings"]["speed"])
}

/// Which keys pass through the app now, other than the reading key.
fn hears_all_keys() -> bool {
    mac(|m| m.watchers.iter().any(|w| w.is_on && w.kinds.contains(&KEY_DOWN)))
}

#[test]
fn a_tap_reads_the_selection_and_the_next_ones_pause_and_go_on() {
    on_a_mac(|| {
        open();
        show_editor(&format!("Before. {LONG} After."), LONG);
        tap();
        until_word("was");
        key_down();
        wait(0.08);
        key_up();
        assert_silent(1.0);
        assert_eq!(status(), "paused");
        tap();
        until("it goes on", || status() == "reading");
        heard_until_idle();
        assert_eq!(words().replace("was was", "was").replace("closed closed", "closed"), LONG);
    });
}

#[test]
fn a_tap_on_something_else_reads_that_instead() {
    on_a_mac(|| {
        open();
        show_editor(LONG, LONG);
        tap();
        until_word("bridge");
        mac(|m| m.apps.clear());
        show_editor("Another text is here.", "Another text");
        tap();
        until_word("Another");
        assert_eq!(heard_until_idle(), "text");
    });
}

#[test]
fn a_slow_tap_is_a_tap_and_a_long_look_at_the_hint_is_not() {
    on_a_mac(|| {
        open();
        show_editor(LONG, LONG);
        for (long, reads) in [(0.02, true), (0.3, true), (0.6, true), (0.9, false), (5.0, false)] {
            key_down();
            wait(long);
            assert_eq!(state()["holding"], long > 0.35, "after {long} seconds");
            key_up();
            wait(0.4);
            assert_eq!(status() != "idle", reads, "after {long} seconds");
            assert_eq!(state()["holding"], false);
            run("stop");
            wait(0.1);
        }
    });
}

#[test]
fn the_key_with_anything_else_is_not_for_us() {
    on_a_mac(|| {
        open();
        show_editor(LONG, LONG);
        let with = |kind, code, flags| {
            key_down();
            wait(0.05);
            assert!(!input(crate::mac::keystroke(kind, code, flags).unwrap()), "the others get this one");
            wait(0.05);
            key_up();
            assert_silent(0.5);
            assert_eq!(status(), "idle");
        };
        with(KEY_DOWN, LETTER, OPTION);
        with(MOUSE_DOWN, 0, OPTION);
        with(FLAGS, 56, OPTION | SHIFT);
        with(FLAGS, RIGHT_OPTION, OPTION | COMMAND);
        // The left one is another key.
        input(crate::mac::keystroke(FLAGS, 58, OPTION).unwrap());
        input(crate::mac::keystroke(FLAGS, 58, 0).unwrap());
        assert_silent(0.5);
        assert_eq!(status(), "idle");
    });
}

#[test]
fn the_arrows_work_while_the_key_is_held_and_belong_to_the_others_otherwise() {
    for (name, key, flag, codes) in [("option", RIGHT_OPTION, OPTION, [LESS, MORE, FASTER, SLOWER]), ("fn", 63, FN, [115, 119, 116, 121])] {
        on_a_mac(|| {
            open();
            ask(json!({ "do": "set", "key": name }));
            let app = show_editor(&format!("{LONG}. {LONG}."), "");
            point_at(&app, "bridge");
            let hold = |on: bool| input(crate::mac::keystroke(FLAGS, key, if on { flag } else { 0 }).unwrap());
            hold(true);
            wait(0.05);
            hold(false);
            until("it reads", || status() == "reading");
            let [less, more, faster, slower] = codes;
            assert!(!press(less, 0), "without the key they are for the app in front");
            hold(true);
            wait(0.2);
            for (code, size, speed_then) in [(less, "sentence", 1.0), (less, "word", 1.0), (more, "sentence", 1.0), (faster, "sentence", 1.05), (slower, "sentence", 1.0), (more, "paragraph", 1.0)] {
                assert!(press(code, flag));
                until("it is done", || state()["size"] == size && (speed() - speed_then).abs() < 0.001);
            }
            assert!(!press(less, flag | COMMAND));
            assert!(!press(LETTER, flag), "letters are never kept");
            hold(false);
            wait(0.3);
            assert_eq!((state()["size"].clone(), state()["holding"].clone()), (json!("paragraph"), json!(false)));
            assert_ne!(status(), "paused", "a hold in which an arrow was used is not a tap");
            assert!(!press(less, 0));
        });
    }
}

#[test]
fn a_held_arrow_acts_once() {
    on_a_mac(|| {
        open();
        let app = show_editor(LONG, "");
        point_at(&app, "bridge");
        tap();
        until("it reads", || status() == "reading");
        key_down();
        wait(0.05);
        for again in 0..10 {
            let event = Event { repeats: again > 0, ..crate::mac::keystroke(KEY_DOWN, FASTER, OPTION).unwrap() };
            assert!(input(event), "repeated ones are kept too");
            wait(0.03);
        }
        input(crate::mac::keystroke(KEY_UP, FASTER, OPTION).unwrap());
        key_up();
        wait(0.2);
        assert!((speed() - 1.05).abs() < 0.001, "{}", speed());
    });
}

#[test]
fn escape_silences_at_once_and_is_ours_only_while_it_means_something() {
    on_a_mac(|| {
        open();
        show_editor(LONG, LONG);
        assert!(!escape(), "nothing is read yet");
        tap();
        until_word("bridge");
        assert!(!press(ESCAPE, COMMAND), "with another key it is a shortcut");
        assert!(escape());
        assert_silent(1.0);
        assert_eq!(status(), "idle");
        assert!(!escape(), "nothing is left to stop");
        // While it looks for the text, and for a moment after a reading.
        tap();
        assert!(escape());
        assert_silent(1.0);
        read("One two.");
        until("it reads", || status() == "reading");
        within(3.0, "it is over", || status() == "idle");
        wait(1.0);
        assert!(escape(), "it puts away the bar");
        wait(0.1);
        assert!(!escape());
        // A notice can be put away too.
        read("");
        wait(0.1);
        assert!(escape());
        assert_eq!(state()["notice"], Value::Null);
        // All keys still pass through here until an arrow that was taken is up.
        read(LONG);
        until_word("bridge");
        key_down();
        wait(0.05);
        assert!(input(crate::mac::keystroke(KEY_DOWN, SLOWER, OPTION).unwrap()));
        key_up();
        run("stop");
        wait(0.1);
        assert!(hears_all_keys() && !escape());
    });
}

/// What the user types is nobody's business: only while something is read do other keys pass through the app at all.
#[test]
fn typed_keys_never_reach_the_app_while_it_waits() {
    on_a_mac(|| {
        open();
        wait(0.5);
        assert!(!hears_all_keys());
        show_editor("One two.", "One two.");
        tap();
        until("it reads", || status() == "reading");
        assert!(hears_all_keys());
        within(3.0, "it is over", || status() == "idle");
        wait(5.0);
        assert!(!hears_all_keys());
    });
}

#[test]
fn a_tap_silences_even_when_the_app_in_front_hangs() {
    on_a_mac(|| {
        open();
        read(LONG);
        until_word("bridge");
        show_editor(LONG, LONG).delay.set(10_000_000_000);
        tap();
        assert_silent(6.0);
        assert_eq!(status(), "paused", "what that app says in the end changes nothing");
        tap();
        within(3.0, "it goes on", || status() == "reading");
    });
}

#[test]
fn a_pause_beats_a_tap_that_is_still_finding_out_what_there_is() {
    on_a_mac(|| {
        open();
        read(LONG);
        until_word("bridge");
        run("pause");
        // Also when the lid is closed right after the tap.
        show_editor(LONG, "").delay.set(1_000_000_000);
        tap();
        wait(0.2);
        run("pause");
        assert_silent(12.0);
        assert_eq!(status(), "paused");
    });
}

#[test]
fn a_tap_counts_when_the_release_of_the_one_before_got_lost() {
    on_a_mac(|| {
        open();
        show_editor(LONG, LONG);
        read(LONG);
        until_word("bridge");
        key_down();
        wait(0.8);
        tap();
        assert_silent(0.5);
        assert_eq!(status(), "paused");
    });
}

#[test]
fn a_tap_is_ready_before_the_key_comes_up() {
    on_a_mac(|| {
        open();
        show_editor(LONG, LONG);
        mac(|m| (m.sound.slow, m.sound.voice) = (90_000_000, 60_000_000));
        key_down();
        wait(0.3);
        assert!(words().is_empty(), "nothing is heard before");
        let up = fibers::now() as f64 / 1e9;
        key_up();
        until("it reads", || !heard().is_empty());
        assert!(heard()[0].at - up < 0.04 || !fibers::is_calm(), "{} seconds", heard()[0].at - up);
        assert!(number(&state()["first_sound_ms"]) < 60.0 || !fibers::is_calm());
        heard_until_idle();
        assert_eq!(words(), LONG);
        // What was only prepared is never heard, and is let go.
        key_down();
        wait(6.0);
        key_up();
        assert_silent(1.0);
        assert_eq!(words(), LONG);
        assert!(!mac(|m| m.sound.is_playing));
    });
}

#[test]
fn a_tap_that_pauses_before_the_prepared_sound_reads_the_new_text() {
    on_a_mac(|| {
        open();
        mac(|m| m.sound.voice = 200_000_000);
        show_editor(LONG, LONG);
        for _ in 0..3 {
            tap();
            wait(0.02);
            run("pause");
            tap();
            within(3.0, "it reads", || status() == "reading");
            wait(1.0);
            run("stop");
            wait(0.3);
        }
    });
}

#[test]
fn the_key_works_as_soon_as_macos_allows_it_and_is_quiet_without() {
    on_a_mac(|| {
        mac(|m| m.may_see_text = false);
        open();
        assert!(mac(|m| m.watchers.is_empty()), "macOS would ask for a second permission");
        until("the user is told", || state()["notice"].as_str().is_some_and(|n| n.contains("permission to see text")));
        assert_eq!(shown().state["missing"], "text");
        show_editor("One two.", "One two.");
        allow_text(true);
        until("it is allowed", || state()["may_see_text"] == true);
        wait(0.1);
        tap();
        until("it reads", || status() == "reading");
        run("stop");
        allow_text(false);
        within(2.0, "it is not allowed", || state()["may_see_text"] == false);
        assert!(mac(|m| m.watchers.is_empty()));
        // A busy macOS can say no although the user said yes, and does not announce that it was wrong.
        mac(|m| m.may_see_text = true);
        within(4.0, "it asked again", || state()["may_see_text"] == true);
        wait(0.1);
        tap();
        until("it reads", || status() == "reading");
    });
}
