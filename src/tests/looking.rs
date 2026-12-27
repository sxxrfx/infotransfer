//! Finding the text: a selection, a paragraph under the pointer, a picture, a copy.

use super::*;
use crate::eyes::{NOTHING, PASSWORD};
use crate::mac::{FLAGS, OPTION};
use crate::sim::apps::SHY;

fn text_after_tap() -> String {
    run("stop");
    tap();
    within(3.0, "it reads or says why not", || status() == "reading" || !state()["notice"].is_null());
    let state = state();
    state["text"].as_str().or(state["notice"].as_str()).unwrap_or_default().into()
}

/// What the helper says it saw: one paragraph of two words.
fn seen() -> Value {
    json!([{ "text": "Cherry trees", "frame": [[100, 100], [200, 20]], "isHead": false, "words": [
        { "from": 0, "length": 6, "place": [[100, 100], [60, 20]] }, { "from": 7, "length": 5, "place": [[170, 100], [50, 20]] }] }])
}

/// A window whose app shows its text only as a picture.
fn show_picture(seen: Option<Value>) {
    mac(|m| {
        m.apps.clear();
        m.sight.seen = seen;
        m.pointer = [150.0, 110.0];
    });
    show(vec![], "", "");
}

fn draw(area: [f64; 4]) {
    key_down();
    until("the hint is up", || state()["holding"] == true);
    window_says(json!({ "do": "drawing" }));
    wait(0.2);
    window_says(json!({ "do": "drew", "box": [[area[0], area[1]], [area[2], area[3]]] }));
    wait(0.05);
    key_up();
}

#[test]
fn a_selection_is_read_wherever_it_is_and_its_words_light_up_in_place() {
    on_a_mac(|| {
        open();
        for kind in ["editor", "page"] {
            mac(|m| m.apps.clear());
            let app = if kind == "editor" { show_editor(PAGE, "The trees in the park") } else { show_page("The trees in the park") };
            assert_eq!(text_after_tap(), "The trees in the park");
            until("a word is marked", || !shown().mark.is_null());
            until("the page is known", || state()["sizes"].as_array().is_some_and(|s| s.len() > 1));
            until_word("trees");
            wait(0.15);
            let place: Rect = serde_json::from_value(shown().mark["word"].clone()).unwrap();
            assert!(place.holds(app.place_of("trees")), "{kind}: {place:?}");
            assert!(!shown().mark["boxes"].as_array().is_none_or(Vec::is_empty) || shown().marks > 1);
            heard_until_idle();
            wait(5.0);
            assert!(shown().mark.is_null(), "nothing stays marked");
            run("stop");
        }
    });
}

#[test]
fn without_a_selection_the_paragraph_under_the_pointer_is_read() {
    on_a_mac(|| {
        open();
        let app = show_page("");
        for (begin, words, text) in [
            ("paragraph", "park", PARAGRAPH),
            ("sentence", "park", "The trees in the park bloomed early."),
            ("word", "park", "park"),
            ("section", "park", &PAGE[..PAGE.find("\n\nSummer").unwrap()]),
            ("page", "park", PAGE),
            ("paragraph", "trees", PARAGRAPH),
            ("paragraph", "Summer", "Summer"),
        ] {
            ask(json!({ "do": "set", "begin": begin }));
            point_at(&app, words);
            tap();
            until("it reads that", || state()["text"] == text);
            until("it reads", || status() == "reading");
            run("stop");
            wait(0.1);
        }
    });
}

#[test]
fn a_page_knows_its_headings_and_leaves_buttons_out() {
    on_a_mac(|| {
        open();
        let app = show_page("");
        point_at(&app, "Hot");
        tap();
        until("the page is known", || ask(json!({ "do": "size", "name": "page" }))["ok"] == true && state()["text"] == PAGE);
        ask(json!({ "do": "size", "name": "section" }));
        assert_eq!(state()["text"], "Summer\n\nHot days came.");
    });
}

#[test]
fn passwords_are_never_read_and_nothing_is_said_about_empty_places() {
    on_a_mac(|| {
        open();
        let secret = |role| Part { role, detail: "AXSecureTextField", text: Some("hunter two".into()), frame: frame(40.0, 40.0, 300.0, 20.0), ..Part::default() };
        show(vec![secret("AXTextField")], "AXTextField", "hunter two");
        mac(|m| m.pointer = [60.0, 50.0]);
        assert_eq!(text_after_tap(), "Passwords are never read aloud.");
        mac(|m| m.apps.clear());
        show(vec![secret("AXTextField")], "", "");
        assert_eq!(text_after_tap(), "Passwords are never read aloud.");
        assert_eq!(ask(json!({ "do": "read-point", "x": 60, "y": 50 }))["ok"], false);
        show_picture(Some(json!([])));
        assert_eq!(text_after_tap(), "There is no text to read here.");
        assert!(words().is_empty());
    });
}

/// Apps built on Chromium stay silent until they are asked to speak.
#[test]
fn an_app_that_must_be_asked_to_speak_is_asked() {
    on_a_mac(|| {
        open();
        show_editor(LONG, "bridge was closed").speaks.set(SHY);
        assert_eq!(text_after_tap(), "bridge was closed");
    });
}

/// What one tap leads to, and after how many seconds.
fn tap_and_wait() -> (String, f64) {
    let start = fibers::now();
    let text = text_after_tap();
    (text, (fibers::now() - start) as f64 / 1e9)
}

#[test]
fn an_app_on_a_busy_mac_gets_more_time_and_is_read_the_moment_it_answers() {
    on_a_mac(|| {
        open();
        mac(|m| m.sight.seen = None);
        for busy in [0.1, 0.4, 0.9] {
            for speaks_up in [false, true] {
                mac(|m| (m.apps.clear(), m.pointer = [790.0, 590.0]));
                let app = show_editor(LONG, "bridge was closed");
                // It does not answer at all, or it has nothing to say yet.
                if speaks_up {
                    app.speaks.set(SHY);
                    app.wakes.set((busy * 1e9) as u64);
                } else {
                    // The words under the pointer do not come instead of the selection.
                    point_at(&app, "winter");
                    app.delay.set(10_000_000_000);
                    let app = app.clone();
                    fibers::later(fibers::now() + (busy * 1e9) as u64, move || app.delay.set(100_000));
                }
                let (text, took) = tap_and_wait();
                assert_eq!(text, "bridge was closed", "busy for {busy} s");
                // One question may be on its way, and then the reading begins.
                assert!(took < busy + 0.5, "{took} s after being busy for {busy} s");
            }
        }
    });
}

#[test]
fn an_app_that_answers_is_not_asked_twice_and_one_that_hangs_not_for_long() {
    on_a_mac(|| {
        open();
        mac(|m| m.sight.seen = None);
        let app = show_editor("", "");
        let named = || {
            let start = fibers::now();
            assert_eq!(ask(json!({ "do": "read-selection", "pid": app.id }))["error"], NOTHING);
            (fibers::now() - start) as f64 / 1e9
        };
        assert!(named() < 0.1, "it said at once that nothing is selected");
        assert!(tap_and_wait().1 < 0.4);
        app.delay.set(10_000_000_000);
        let took = named();
        assert!((0.9..1.5).contains(&took), "{took}");
        // The same words come for an app that never says anything, once it had its time.
        app.delay.set(100_000);
        app.speaks.set(SHY);
        app.wakes.set(SHY / 2);
        let took = named();
        assert!((1.1..1.4).contains(&took), "{took}");
        assert!(named() < 0.1, "it had its time already");
    });
}

#[test]
fn a_paragraph_does_not_wait_for_an_app_that_says_nothing() {
    on_a_mac(|| {
        open();
        let app = show_page("");
        app.speaks.set(SHY);
        app.wakes.set(SHY / 2);
        point_at(&app, "park");
        let (text, took) = tap_and_wait();
        assert_eq!(text, PARAGRAPH);
        assert!(took < 0.6, "{took}");
    });
}

/// The answer that this is a password may be the one that comes too late.
#[test]
fn a_password_in_a_busy_app_is_not_read_either() {
    on_a_mac(|| {
        open();
        for busy in 0..40 {
            mac(|m| m.apps.clear());
            let field = Part { role: "AXTextField", detail: "AXSecureTextField", text: Some("hunter two".into()), ..Part::default() };
            let app = show(vec![field], "AXTextField", "hunter two");
            app.delay.set(20_000_000);
            for (after, delay) in [(busy * 5_000_000, 10_000_000_000), (600_000_000, 20_000_000)] {
                let app = app.clone();
                fibers::later(fibers::now() + after, move || app.delay.set(delay));
            }
            assert_eq!(text_after_tap(), PASSWORD);
            run("stop");
        }
        assert_eq!(words(), "");
    });
}

#[test]
fn escape_and_a_newer_tap_do_not_wait_for_a_busy_app() {
    on_a_mac(|| {
        open();
        show_editor(LONG, LONG).delay.set(10_000_000_000);
        tap();
        wait(0.3);
        run("stop");
        assert_silent(3.0);
        assert!(state()["notice"].is_null(), "nobody waits for that answer any more");
        tap();
        wait(0.3);
        mac(|m| m.apps.clear());
        show_editor("Quick words", "Quick words");
        let (text, took) = tap_and_wait();
        assert_eq!(text, "Quick words");
        assert!(took < 1.0, "{took}");
    });
}

#[test]
fn text_in_a_picture_is_read_and_marked_where_it_was_seen() {
    on_a_mac(|| {
        open();
        show_picture(Some(seen()));
        assert_eq!(text_after_tap(), "Cherry trees");
        until("a word is marked", || !shown().mark.is_null());
        assert_eq!(shown().mark["word"], json!([[100.0, 100.0], [60.0, 20.0]]));
        assert_eq!(mac(|m| m.sight.asked[0].clone()), ["0", "0", "800", "600", &shown().id.to_string(), &(mac(|m| m.apps[0].id) * 10).to_string()]);
    });
}

#[test]
fn a_box_is_read_while_the_key_is_held_and_after_it() {
    on_a_mac(|| {
        open();
        mac(|m| m.sight.seen = Some(seen()));
        draw([90.0, 90.0, 220.0, 40.0]);
        until("it reads", || status() == "reading");
        assert_eq!((state()["text"].clone(), state()["looking"].clone()), (json!("Cherry trees"), json!(false)));
        assert_eq!(mac(|m| m.sight.asked[0][..4].to_vec()), ["90", "90", "220", "40"]);
        run("stop");
        // Without the key there is no box, and a click without a box is nothing.
        assert_eq!(ask(json!({ "do": "draw", "x": 0, "y": 0, "width": 9, "height": 9 }))["ok"], false);
        key_down();
        until("the hint is up", || state()["holding"] == true);
        window_says(json!({ "do": "drawing" }));
        window_says(json!({ "do": "drew", "box": null }));
        wait(0.1);
        key_up();
        assert_silent(1.0);
        assert_eq!((status(), mac(|m| m.sight.asked.len())), ("idle".into(), 1));
    });
}

#[test]
fn words_in_a_box_are_marked_until_another_window_lies_over_them() {
    on_a_mac(|| {
        open();
        show_picture(Some(json!([{ "text": LONG, "frame": [[100, 100], [600, 20]], "isHead": false, "words": [
            { "from": 0, "length": LONG.len(), "place": [[100, 100], [600, 20]] }] }])));
        draw([90.0, 90.0, 620.0, 40.0]);
        until("a word is marked", || !shown().mark.is_null());
        show(vec![], "", "");
        within(1.0, "the mark is gone", || shown().mark.is_null());
        assert_eq!(status(), "reading");
        mac(|m| m.apps.remove(0));
        within(1.0, "it is back", || !shown().mark.is_null());
    });
}

#[test]
fn a_box_that_escape_ended_is_not_read() {
    on_a_mac(|| {
        open();
        mac(|m| m.sight.seen = Some(seen()));
        for late in [false, true] {
            key_down();
            until("the hint is up", || state()["holding"] == true);
            window_says(json!({ "do": "drawing" }));
            wait(0.2);
            if late {
                mac(|m| m.sight.slow = 500_000_000);
                window_says(json!({ "do": "drew", "box": [[0, 0], [90, 90]] }));
                wait(0.1);
            }
            assert!(escape());
            key_up();
            if !late {
                window_says(json!({ "do": "drew", "box": [[0, 0], [90, 90]] }));
            }
            assert_silent(1.5);
            assert_eq!((state()["looking"].clone(), state()["notice"].clone(), status()), (json!(false), Value::Null, "idle".into()));
        }
    });
}

#[test]
fn a_picture_that_cannot_be_read_says_what_the_user_can_do() {
    on_a_mac(|| {
        open();
        for (seen, may_see, notice) in [
            (None, true, "The picture could not be read. Try again."),
            (Some(json!([])), true, "There is no text in that box."),
            (Some(seen()), false, "InfoTransfer needs your permission to see the screen."),
        ] {
            mac(|m| (m.sight.seen, m.may_see_screen) = (seen, may_see));
            draw([90.0, 90.0, 220.0, 40.0]);
            until("the user is told", || state()["notice"] == notice);
            until("the window knows", || shown().state["notice"] == notice);
            assert_eq!(shown().state["missing"], if may_see { Value::Null } else { json!("screen") });
            run("stop");
        }
    });
}

#[test]
fn a_late_picture_says_nothing_over_a_newer_reading() {
    on_a_mac(|| {
        open();
        mac(|m| (m.sight.slow, m.sight.seen) = (1_000_000_000, Some(json!([]))));
        draw([90.0, 90.0, 220.0, 40.0]);
        until("the box is looked at", || state()["looking"] == true);
        read(LONG);
        for _ in 0..50 {
            wait(0.05);
            assert_eq!((state()["looking"].clone(), state()["notice"].clone()), (json!(false), Value::Null));
        }
        assert_eq!(status(), "reading");
    });
}

/// It gets macOS ready for the next picture then, which can take a minute.
#[test]
fn nobody_waits_for_what_the_helper_does_after_its_answer() {
    on_a_mac(|| {
        open();
        mac(|m| (m.sight.seen, m.sight.prepares) = (Some(seen()), 60_000_000_000));
        for _ in 0..2 {
            draw([90.0, 90.0, 220.0, 40.0]);
            within(1.0, "it reads", || status() == "reading");
            run("stop");
            wait(0.3);
        }
    });
}

#[test]
fn a_picture_that_was_scrolled_meanwhile_is_read_without_marks() {
    on_a_mac(|| {
        open();
        show_picture(Some(seen()));
        mac(|m| m.sight.slow = 500_000_000);
        for scrolls in ["never", "before", "during"] {
            let before = shown().marks;
            draw([90.0, 90.0, 220.0, 40.0]);
            until("the window knows where the picture is", || shown().state["picture"] == json!([200.0, 110.0]));
            if scrolls == "before" {
                window_says(json!({ "do": "lose" }));
            }
            until("it reads", || status() == "reading");
            if scrolls == "during" {
                until("a word is marked", || !shown().mark.is_null());
                window_says(json!({ "do": "lose" }));
                until("the mark is gone", || shown().mark.is_null());
            }
            heard_until_idle();
            assert_eq!(shown().marks > before, scrolls != "before", "it scrolls {scrolls}");
            run("stop");
            wait(0.2);
        }
        assert_eq!(words(), "Cherry trees Cherry trees Cherry trees");
    });
}

#[test]
fn marks_follow_a_page_that_scrolls_and_go_when_the_word_is_out_of_sight() {
    on_a_mac(|| {
        open();
        let text = format!("{LONG}\n").repeat(3);
        show_editor(&text, &LONG[..LONG.find("river").unwrap() + 5]);
        tap();
        until("a word is marked", || !shown().mark.is_null());
        let before = number(&shown().mark["word"][0][1]);
        scroll(10.0);
        within(0.5, "the mark moved", || !shown().mark.is_null() && number(&shown().mark["word"][0][1]) == before - 10.0);
        scroll(300.0);
        within(1.0, "the mark is gone", || shown().mark.is_null() && shown().state["in_place"] == false);
        assert_eq!(status(), "reading");
        // Another window lies over the text now.
        scroll(0.0);
        until("a word is marked", || !shown().mark.is_null());
        let other = show(vec![], "", "");
        within(1.0, "the mark is gone", || shown().mark.is_null());
        mac(|m| m.apps.retain(|app| app.id != other.id));
        run("stop");
    });
}

#[test]
fn what_was_copied_is_read_unless_it_is_secret_or_no_text() {
    on_a_mac(|| {
        open();
        for (text, is_secret, notice) in [
            (Some("Copied words"), false, None),
            (Some("hunter two"), true, Some("Passwords are never read aloud.")),
            (Some("  "), false, Some("Nothing readable has been copied.")),
            (None, false, Some("Nothing readable has been copied.")),
        ] {
            mac(|m| m.copied = Copied { text: text.map(String::from), is_secret, slow: 0 });
            run("read-clipboard");
            match notice {
                Some(notice) => assert_eq!(state()["notice"], notice),
                None => until("it reads", || status() == "reading" && state()["text"] == "Copied words"),
            }
            wait(1.0);
        }
        assert_eq!(words(), "Copied words");
    });
}

#[test]
fn a_wish_that_took_long_does_not_come_after_something_newer() {
    on_a_mac(|| {
        open();
        mac(|m| m.copied = Copied { text: Some("Copied a while ago".into()), is_secret: false, slow: 600_000_000 });
        let newer: [(&str, &dyn Fn(), &str); 5] = [
            ("escape", &|| assert!(escape()), "idle"),
            ("a tap", &|| _ = (tap(), wait(0.1)), "paused"),
            ("read", &|| _ = read(LONG), "reading"),
            ("pause", &|| _ = run("pause"), "paused"),
            ("again", &|| _ = run("again"), "reading"),
        ];
        for (name, act, then) in newer {
            show_editor(LONG, LONG);
            read(LONG);
            until("it reads", || status() == "reading");
            let wish = send(json!({ "do": "read-clipboard" }));
            wait(0.2);
            act();
            assert_eq!(wish.recv().unwrap()["late"], true, "{name}");
            wait(0.3);
            assert_eq!(status(), then, "{name}");
            run("stop");
        }
        assert!(!words().contains("Copied"));
    });
}

#[test]
fn a_place_and_a_part_of_the_screen_can_be_read_by_a_command() {
    on_a_mac(|| {
        open();
        let app = show_page("");
        let [x, y] = app.place_of("trees");
        assert_eq!(ask(json!({ "do": "read-point", "x": x, "y": y, "size": "sentence" }))["text"], "The trees in the park bloomed early.");
        assert_eq!(ask(json!({ "do": "read-selection" }))["ok"], false);
        mac(|m| m.sight.seen = Some(seen()));
        assert_eq!(ask(json!({ "do": "read-area", "x": 1, "y": 2, "width": 300, "height": 40 }))["text"], "Cherry trees");
        assert_eq!(ask(json!({ "do": "read-area", "x": 1 }))["ok"], false);
        mac(|m| m.apps.clear());
        show_page("Hot days");
        assert_eq!(ask(json!({ "do": "read-selection" }))["text"], "Hot days");
    });
}

/// An app that answers slowly costs time, and never the user's other keys.
#[test]
fn a_slow_app_is_read_too_and_a_newer_tap_wins() {
    on_a_mac(|| {
        open();
        show_editor("Slow words here", "Slow words here").delay.set(100_000_000);
        assert_eq!(text_after_tap(), "Slow words here");
        run("stop");
        tap();
        show_editor("Quick words", "Quick words");
        wait(0.05);
        input(crate::mac::keystroke(FLAGS, RIGHT_OPTION, OPTION).unwrap());
        wait(0.05);
        input(crate::mac::keystroke(FLAGS, RIGHT_OPTION, 0).unwrap());
        within(3.0, "it reads", || status() == "reading");
        wait(1.0);
        assert_eq!(state()["text"], "Quick words");
    });
}
