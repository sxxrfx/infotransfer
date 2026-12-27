//! What has to be true for the user, tried on a pretend Mac.

mod anyone;
mod commands;
mod keeping;
mod keys;
mod looking;
mod reading;
mod sizes;
mod windows;

use crate::mac::Rect;
use crate::sim::apps::{App, Part, frame};
use crate::sim::*;
use serde_json::{Value, json};
use std::rc::Rc;

/// Every word lasts a fifth of a second, and all are different.
const LONG: &str = "The old bridge was closed for winter so we walked along that river until first houses came into view and nobody had lit \
    any lamp yet while one dog looked at us from some doorway then went back to sleep";

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

/// Opens the app as it is after the first launch, at a speed that is easy to count with.
fn open() {
    open_app(json!({ "welcomed": true, "speed": 1.0 }));
}

/// Whether nothing is left in memory that only a reading needs.
fn is_at_rest() -> bool {
    let state = state();
    state["window_pid"] == 0 && state["voice_in_memory"] == false && !mac(|m| m.sound.is_playing)
}

/// What is heard from now on, once it is silent.
#[track_caller]
fn heard_until_idle() -> String {
    let before = heard().len();
    within(60.0, "it is over", || status() == "idle");
    wait(0.1);
    heard()[before..].iter().map(|h| h.word.as_str()).collect::<Vec<_>>().join(" ")
}

/// No sound comes out any more, for as long as the test looks.
#[track_caller]
fn assert_silent(seconds: f64) {
    // One round of the speakers can be under way, and stopping fades out for 8 ms.
    wait(0.03);
    let from = fibers::now();
    wait(seconds);
    assert!(mac(|m| m.sound.is_silent_since(from)), "sound came out: {:?}", heard().last());
}

/// Waits until one word is heard.
#[track_caller]
fn until_word(word: &str) {
    within(60.0, word, || heard().last().is_some_and(|h| h.word == word));
}

// MARK: Apps with text in them

fn part(role: &'static str, place: Rect, parts: Vec<Part>) -> Part {
    Part { role, frame: place, parts, ..Part::default() }
}

/// An app in front, with one window.
fn show(parts: Vec<Part>, focus: &str, selected: &str) -> Rc<App> {
    let app = Rc::new(App::new(part("AXWindow", frame(0.0, 0.0, 800.0, 600.0), parts), |part| part.role == focus, selected));
    mac(|m| m.apps.insert(0, app.clone()));
    app
}

/// A text editor.
fn show_editor(text: &str, selected: &str) -> Rc<App> {
    let area = Part { role: "AXTextArea", text: Some(text.into()), frame: frame(40.0, 40.0, 700.0, 500.0), ..Part::default() };
    show(vec![part("AXScrollArea", frame(40.0, 40.0, 700.0, 500.0), vec![area])], "AXTextArea", selected)
}

const PARAGRAPH: &str = "It was warm. The trees in the park bloomed early.";

/// A web page: a heading, a paragraph with a link in it, another heading and paragraph.
fn show_page(selected: &str) -> Rc<App> {
    let piece = |from: usize, y: f64, words: &str| Part {
        role: "AXStaticText",
        text: Some(words.into()),
        frame: frame(40.0 + from as f64 * 10.0, y, words.len() as f64 * 10.0, 20.0),
        ..Part::default()
    };
    let link = part("AXLink", frame(210.0, 100.0, 90.0, 20.0), vec![piece(17, 100.0, "trees in ")]);
    let paragraph = vec![piece(0, 100.0, "It was warm. The "), link, piece(26, 100.0, "the park bloomed early.")];
    let parts = vec![
        part("AXHeading", frame(40.0, 40.0, 700.0, 20.0), vec![piece(0, 40.0, "Spring")]),
        part("AXGroup", frame(40.0, 100.0, 700.0, 20.0), paragraph),
        part("AXHeading", frame(40.0, 200.0, 700.0, 20.0), vec![piece(0, 200.0, "Summer")]),
        part("AXGroup", frame(40.0, 260.0, 700.0, 20.0), vec![piece(0, 260.0, "Hot days came.")]),
        part("AXButton", frame(40.0, 400.0, 100.0, 20.0), vec![piece(0, 400.0, "Subscribe")]),
    ];
    show(vec![part("AXWebArea", frame(0.0, 0.0, 800.0, 600.0), parts)], "AXWebArea", selected)
}

const PAGE: &str = "Spring\n\nIt was warm. The trees in the park bloomed early.\n\nSummer\n\nHot days came.";

fn point_at(app: &App, words: &str) {
    let place = app.place_of(words);
    mac(|m| m.pointer = place);
}
