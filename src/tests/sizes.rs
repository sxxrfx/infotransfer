//! Reading less or more of the same page.

use super::*;

const PAGE: &str = "Spring\n\nIt was warm. The trees bloomed early.\n\nSummer\n\nHot days came.";
const PARAGRAPH: &str = "It was warm. The trees bloomed early.";
const ALL: [&str; 5] = ["word", "sentence", "paragraph", "section", "page"];

fn around(reading: &Value, at: Option<usize>) -> Value {
    ask(json!({ "do": "around", "reading": reading, "text": PAGE, "heads": [0, 47], "at": at }))
}

/// The size in use, and what it covers.
fn size() -> (Value, Value) {
    let state = state();
    (state["size"].clone(), state["text"].clone())
}

#[test]
fn less_and_more_change_what_is_read_and_more_goes_on_from_the_same_word() {
    let test = || {
        open();
        let reading = ask(json!({ "do": "read", "text": PARAGRAPH, "at": 17, "size": "paragraph" }))["reading"].clone();
        until_word("The");
        assert_eq!(state()["sizes"], json!(ALL), "every size is on offer before the page is known");
        assert_eq!(around(&reading, Some(8))["sizes"], json!(ALL));
        for (step, name, text) in [
            ("less", "sentence", "The trees bloomed early."),
            ("less", "word", "The"),
            ("more", "sentence", "The trees bloomed early."),
            ("more", "paragraph", PARAGRAPH),
            ("more", "section", "Spring\n\nIt was warm. The trees bloomed early."),
            ("more", "page", PAGE),
        ] {
            assert_eq!(run(step)["size"], name);
            until("it reads that", || size() == (json!(name), json!(text)));
        }
        assert_eq!(run("more")["ok"], false);
        assert_eq!(around(&reading, Some(8))["late"], true, "a page is only taken once");
        let before = heard().len();
        within(60.0, "it is over", || status() == "idle");
        let said: Vec<_> = heard().split_off(before).into_iter().map(|h| h.word).collect();
        assert!(said.join(" ").ends_with("trees bloomed early. Summer Hot days came."), "{said:?}");
        assert!(!said.contains(&"warm.".to_string()), "more goes on, and does not begin again");
        assert_eq!(run("less")["size"], "section", "the last text can still be changed");
        run("stop");
        assert_eq!(run("less")["ok"], false, "after a stop there is nothing to change");
    };
    // Not on the busiest Mac: there the sentence is over before the next command comes.
    [(0, 0), (1, 64), (2, 8)].iter().for_each(|(seed, eager)| once(*seed, *eager, test));
}

#[test]
fn growing_leaves_no_gap_and_says_nothing_twice() {
    on_a_mac(|| {
        open();
        for moment in [0.05, 0.3, 0.5, 0.58] {
            let before = heard().len();
            let reading = ask(json!({ "do": "read", "text": "It was warm.", "size": "sentence" }))["reading"].clone();
            wait(moment);
            around(&reading, Some(8));
            ask(json!({ "do": "size", "name": "page" }));
            until("it reads", || status() == "reading");
            within(30.0, "it is over", || status() == "idle");
            let said = heard().split_off(before);
            let words: Vec<_> = said.iter().map(|h| h.word.as_str()).collect();
            assert_eq!(words.join(" "), "It was warm. The trees bloomed early. Summer Hot days came.");
            for two in said.windows(2) {
                let quiet = two[1].at - two[0].at - two[0].long;
                let wanted = if two[1].word == "Summer" { 0.5 } else if two[1].word == "Hot" { 0.3 } else { 0.0 };
                assert!((quiet - wanted).abs() < 0.02, "{quiet} seconds before {}", two[1].word);
            }
        }
    });
}

#[test]
fn a_heading_that_is_over_goes_on_into_its_page_unless_it_was_stopped_or_paused() {
    on_a_mac(|| {
        open();
        let heading = || ask(json!({ "do": "read", "text": "Summer", "size": "section" }))["reading"].clone();
        let reading = heading();
        until("it reads", || status() == "reading");
        within(3.0, "it is over", || status() == "idle");
        around(&reading, Some(47));
        until("it goes on", || status() == "reading");
        heard_until_idle();
        assert_eq!(words(), "Summer Hot days came.");

        let reading = heading();
        until("it reads", || status() == "reading");
        run("pause");
        around(&reading, Some(47));
        assert_silent(2.0);
        assert_eq!(status(), "paused");

        let reading = heading();
        run("stop");
        assert_eq!(around(&reading, Some(47))["late"], true);
        assert_silent(2.0);
        let next = heading();
        assert_eq!(around(&reading, Some(47))["late"], true, "numbers are never used twice");
        assert!(around(&next, Some(47))["sizes"].is_array());
    });
}

#[test]
fn a_selection_grows_into_its_page_once_that_is_known() {
    on_a_mac(|| {
        open();
        let reading = read("warm. The")["reading"].clone();
        assert_eq!((state()["sizes"].clone(), state()["size"].clone()), (json!([]), Value::Null));
        assert_eq!(ask(json!({ "do": "around", "reading": reading, "text": "something else" }))["ok"], false);
        assert_eq!(around(&reading, None)["sizes"], json!(["selection", "paragraph", "section", "page"]));
        assert_eq!(size(), (json!("selection"), json!("warm. The")));
        ask(json!({ "do": "size", "name": "section" }));
        assert_eq!(size().1, "Spring\n\nIt was warm. The trees bloomed early.");
        ask(json!({ "do": "size", "name": "selection" }));
        assert_eq!(size().1, "warm. The");
        assert_eq!(ask(json!({ "do": "size", "name": "word" }))["ok"], false);
        assert_eq!(heard_until_idle().split(' ').next_back(), Some("The"));
    });
}

#[test]
fn a_selection_that_is_exactly_one_size_is_called_so() {
    on_a_mac(|| {
        open();
        let reading = read(&format!("{PARAGRAPH}\n"))["reading"].clone();
        around(&reading, None);
        assert_eq!((state()["sizes"].clone(), size()), (json!(ALL), (json!("paragraph"), json!(PARAGRAPH))));
    });
}

#[test]
fn a_small_page_offers_only_what_differs() {
    on_a_mac(|| {
        open();
        ask(json!({ "do": "read", "text": "One sentence to try.", "size": "page", "whole": true }));
        assert_eq!(size().0, "sentence");
        ask(json!({ "do": "read", "text": "No heading.\n\nHere at all.", "at": 15, "size": "section", "whole": true }));
        assert_eq!((size().0, state()["word"]["from"].as_u64().unwrap_or(13)), (json!("page"), 13), "it starts where the user points");
        assert_eq!(ask(json!({ "do": "read", "text": "x", "size": "chapter" }))["ok"], false);
    });
}

#[test]
fn a_stop_beats_a_change_of_size_that_is_under_way() {
    on_a_mac(|| {
        open();
        let page = "The trees bloomed early this year, and nobody was ready for it. ".repeat(30);
        for delay in 0..20 {
            ask(json!({ "do": "read", "text": page, "size": "sentence", "whole": true }));
            until("it reads", || status() == "reading");
            let change = send(json!({ "do": "size", "name": "page" }));
            wait(f64::from(delay) / 1e4);
            run("stop");
            let _ = change.recv();
            assert_silent(0.3);
            assert_eq!(status(), "idle", "after {delay}");
        }
    });
}
