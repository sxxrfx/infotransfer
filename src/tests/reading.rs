//! Reading, pausing, stopping, and sound outputs that misbehave.

use super::*;
use std::time::Duration;

#[test]
fn every_word_is_heard_once_in_its_order_and_lights_up_with_it() {
    on_a_mac(|| {
        open();
        read(LONG);
        until("it reads", || status() == "reading");
        let (mut lit, mut at) = (vec![], vec![]);
        while status() != "idle" {
            let state = state();
            if let Some(word) = state["word"]["text"].as_str()
                && lit.last().is_none_or(|last| last != word)
            {
                lit.push(word.to_string());
                at.push(fibers::now() as f64 / 1e9);
                assert!(state["word"]["from"].as_u64().is_some_and(|from| LONG[from as usize..].starts_with(word)));
            }
            wait(0.01);
        }
        assert_eq!(words(), LONG);
        assert_eq!(lit.join(" "), LONG);
        // The window program starts with the first word, and `state` waits for it.
        for (one, at) in heard().iter().zip(at).skip(1) {
            // One round of the speakers is taken before it is heard.
            assert!(at > one.at - 0.011 && (at < one.at + 0.03 || !fibers::is_calm()), "{} lights up {} seconds after it is heard", one.word, at - one.at);
        }
        assert!(heard().iter().all(|h| (0.19..0.21).contains(&h.long)), "a word was cut: {:?}", heard());
    });
}

#[test]
fn the_first_word_is_heard_within_a_quarter_of_a_second() {
    on_a_mac(|| {
        open();
        mac(|m| (m.sound.slow, m.sound.voice) = (90_000_000, 60_000_000));
        let asked = fibers::now() as f64 / 1e9;
        read(LONG);
        until("the first sound is measured", || !state()["first_sound_ms"].is_null() && !heard().is_empty());
        assert!(heard()[0].at - asked < 0.25, "{}", heard()[0].at - asked);
        let told = number(&state()["first_sound_ms"]);
        assert!((told / 1e3 - (heard()[0].at - asked)).abs() < 0.02, "it says {told} ms");
    });
}

#[test]
fn a_pause_is_silent_at_once_and_goes_on_from_the_same_word() {
    on_a_mac(|| {
        open();
        read(LONG);
        until_word("closed");
        run("pause");
        assert_silent(2.0);
        assert_eq!((status(), state()["word"]["text"].clone()), ("paused".into(), json!("closed")));
        run("resume");
        until("it reads", || status() == "reading");
        heard_until_idle();
        let mut all = words();
        all = all.replace("closed closed", "closed");
        assert_eq!(all, LONG, "nothing is missing and nothing is said again");
    });
}

#[test]
fn a_long_pause_lets_the_voice_and_the_speakers_go() {
    on_a_mac(|| {
        open();
        // More than fits in the queue, so the voice is needed again.
        let text = "One two three four. ".repeat(100);
        read(&text);
        until("it reads", || status() == "reading");
        wait(3.0);
        run("pause");
        wait(1.0);
        assert!(!mac(|m| m.sound.is_playing), "macOS keeps the Mac awake for a sound output that is open");
        wait(25.0);
        assert_eq!((state()["voice_in_memory"].clone(), status()), (json!(false), "paused".into()));
        run("resume");
        within(400.0, "it is over", || status() == "idle");
        assert_eq!(words().replace(' ', "").len(), text.replace(' ', "").len());
    });
}

#[test]
fn stop_is_silent_at_once_whatever_is_on_its_way() {
    on_a_mac(|| {
        open();
        for (voice, moment) in [(0, 0.0), (0, 0.4), (300_000_000, 0.05), (300_000_000, 0.35), (60_000_000, 1.0)] {
            mac(|m| m.sound.voice = voice);
            read("One two.\n\nThree four.\n\nFive six seven eight nine ten.");
            wait(moment);
            run("stop");
            assert_eq!(status(), "idle");
            assert_silent(1.5);
        }
    });
}

#[test]
fn it_never_says_reading_without_sound() {
    on_a_mac(|| {
        open();
        mac(|m| m.sound.is_dead = true);
        read(LONG);
        within(6.0, "the user is told", || {
            assert_ne!(status(), "reading");
            state()["notice"].as_str().is_some_and(|n| n.contains("No sound is coming out"))
        });
        assert_eq!((status(), mac(|m| m.sound.starts)), ("idle".into(), 2), "one more try before giving up");
        mac(|m| m.sound.is_dead = false);
        read(LONG);
        until("it reads", || status() == "reading");
        assert_eq!(state()["notice"], Value::Null);
    });
}

#[test]
fn an_output_that_refuses_or_dies_is_opened_again() {
    on_a_mac(|| {
        open();
        mac(|m| m.sound.refuses = 1);
        read(LONG);
        within(3.0, "it reads", || status() == "reading");
        assert_eq!((state()["notice"].clone(), mac(|m| m.sound.starts)), (Value::Null, 2));
        until_word("was");
        mac(|m| m.sound.is_dead = true);
        within(3.0, "it is opened again", || mac(|m| m.sound.starts) == 3);
        mac(|m| m.sound.is_dead = false);
        heard_until_idle();
        assert!(words().ends_with("went back to sleep"));
    });
}

#[test]
fn an_output_that_never_starts_is_reported_and_holds_nothing_up() {
    on_a_mac(|| {
        open();
        mac(|m| m.sound.hangs = true);
        for _ in 0..2 {
            read(LONG);
            within(12.0, "the user is told", || !state()["notice"].is_null() && status() == "idle");
        }
        assert_eq!(mac(|m| m.sound.starts), 1, "one start hangs, not one more for every try");
        read(LONG);
        run("stop");
        mac(|m| m.sound.hangs = false);
        assert_silent(2.0);
        read(LONG);
        within(3.0, "it reads", || status() == "reading");
    });
}

#[test]
fn a_new_sound_output_is_used_at_once() {
    on_a_mac(|| {
        open();
        read(LONG);
        until_word("was");
        mac(|m| m.sound.has_moved = true);
        within(1.0, "it is opened again", || mac(|m| m.sound.starts) == 2 && status() == "reading");
        heard_until_idle();
        assert!(words().ends_with("went back to sleep"));
    });
}

/// Headphones without a wire are late.
#[test]
fn words_light_up_when_they_are_heard_not_when_they_are_sent() {
    on_a_mac(|| {
        open();
        mac(|m| m.sound.delay = Duration::from_millis(600));
        read(LONG);
        until("a word lights up", || !state()["word"].is_null());
        until("the second one does", || state()["word"]["text"] == "old");
        let sent = heard()[1].at;
        let late = fibers::now() as f64 / 1e9 - sent;
        assert!(late > 0.55 && (late < 0.7 || !fibers::is_calm()), "{late}");
        assert!(number(&state()["first_sound_ms"]) >= 600.0);
        let last = heard_until_idle();
        assert!(last.ends_with("sleep"));
        let end = heard().last().unwrap().clone();
        assert!(fibers::now() as f64 / 1e9 >= end.at + end.long + 0.55, "it ended before the last word was heard");
    });
}

#[test]
fn paragraphs_are_apart_as_long_as_the_user_wants() {
    on_a_mac(|| {
        open();
        for silence in [0.5, 1.2, 0.0] {
            ask(json!({ "do": "set", "silence": silence }));
            // Paragraphs that cannot be read make no pauses of their own.
            for text in ["One two.\n\nThree four.", "One two.\n\n日本語\n\n中文\n\nThree four."] {
                let before = heard().len();
                read(text);
                until("it reads", || status() == "reading");
                heard_until_idle();
                let said = heard().split_off(before);
                let quiet = said[2].at - said[1].at - said[1].long;
                assert!((quiet - silence).abs() < 0.02, "{quiet} instead of {silence}");
            }
        }
    });
}

#[test]
fn a_new_speed_goes_on_from_the_same_word() {
    on_a_mac(|| {
        open();
        read(LONG);
        until_word("bridge");
        ask(json!({ "do": "set", "speed": 2.0 }));
        until_word("closed");
        wait(0.02);
        let said = heard();
        let (last, before) = (said.last().unwrap(), &said[said.len() - 2]);
        assert_eq!(before.word, "was");
        assert!((last.at - before.at - 0.1).abs() < 0.02, "words are half as long now");
        run("pause");
        run("slower");
        assert_silent(1.0);
        assert_eq!(status(), "paused", "a new speed does not end a pause");
        run("resume");
        heard_until_idle();
        assert!(words().ends_with("then went back to sleep"));
    });
}

#[test]
fn going_on_from_the_first_word_of_a_sentence_does_not_make_the_one_before_again() {
    on_a_mac(|| {
        open();
        read("One two.\n\nThree four five.");
        until_word("Three");
        let made = || mac(|m| m.sound.words.len());
        let before = made();
        ask(json!({ "do": "set", "speed": 1.5 }));
        until_word("four");
        assert_eq!(made() - before, 3);
    });
}

#[test]
fn quick_changes_of_mind_end_with_the_last_one() {
    on_a_mac(|| {
        open();
        for i in 0..30 {
            read(&format!("text number {i} {LONG}"));
            match i % 5 {
                0 => _ = run("stop"),
                1 => _ = run("toggle"),
                _ => {}
            }
        }
        read("only that very last one");
        until("it reads", || status() == "reading");
        assert_eq!(state()["text"], "only that very last one");
        heard_until_idle();
        assert!(words().ends_with("only that very last one"));
    });
}

#[test]
fn it_says_plainly_what_it_cannot_read() {
    on_a_mac(|| {
        open();
        for (text, problem) in [("日本語", "English"), ("  \n ", "no text to read"), (&"word ".repeat(500_000), "too long")] {
            read(text);
            until("the user is told", || state()["notice"].as_str().is_some_and(|n| n.contains(problem)) && status() == "idle");
        }
        // It goes away by itself, and with the next reading.
        within(6.5, "the notice is gone", || state()["notice"].is_null());
        read("");
        read(LONG);
        assert_eq!(state()["notice"], Value::Null);
        run("stop");
        mac(|m| m.sound.is_missing = true);
        wait(25.0);
        read(LONG);
        until("the user is told", || state()["notice"].as_str().is_some_and(|n| n.contains("voice is missing")));
        assert_eq!(status(), "idle");
    });
}

#[test]
fn the_sample_and_the_last_piece_can_be_heard_again() {
    on_a_mac(|| {
        open();
        assert_eq!(run("again")["ok"], false);
        read("Cherry trees.");
        until("it reads", || status() == "reading");
        assert_eq!(heard_until_idle(), "trees.");
        run("again");
        until("it reads", || status() == "reading");
        heard_until_idle();
        assert_eq!(words(), "Cherry trees. Cherry trees.");
        run("sample");
        until("it reads", || status() == "reading");
        assert!(heard_until_idle().ends_with("between two paragraphs."));
        assert_eq!(run("again")["ok"], false, "a sample is nothing to go back to");
    });
}

#[test]
fn a_long_text_never_waits_in_memory_as_sound() {
    on_a_mac(|| {
        open();
        read(&format!("{LONG}. ").repeat(60));
        wait(20.0);
        let made = mac(|m| m.sound.made());
        assert!(made as f64 * 0.2 - 20.0 < 45.0, "{made} words were made for 20 seconds");
        run("stop");
    });
}

#[test]
fn quitting_closes_the_sound_first_and_waits_for_nobody() {
    for hangs in [false, true] {
        on_a_mac(|| {
            open();
            if !hangs {
                read(LONG);
                until("it reads", || status() == "reading");
            }
            mac(|m| m.sound.hangs = hangs);
            read(LONG);
            wait(0.05);
            let asked = fibers::now();
            assert_eq!(run("quit")["ok"], true);
            assert_eq!(run("state")["ok"], false, "a copy opened now must not think that this one runs");
            until_ended();
            assert!(fibers::now() - asked < 1_500_000_000);
            assert!(!mac(|m| m.sound.played_at_exit), "macOS can keep the sound output of an ended program running");
        });
    }
}

#[test]
fn text_can_be_waited_for_by_a_script() {
    on_a_mac(|| {
        open();
        read("One two three.");
        assert_eq!(ask(json!({ "do": "wait", "for": "reading", "seconds": 2 }))["status"], "reading");
        assert_eq!(ask(json!({ "do": "wait", "seconds": 0.1 }))["ok"], false);
        assert_eq!(ask(json!({ "do": "wait" }))["status"], "idle");
    });
}
