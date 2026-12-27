//! Keeps the window program and the keys in step with what is being heard.

use crate::app::{self, App, EYES, later};
use crate::eyes::{self, words};
use crate::mac::Rect;
use crate::reader::Status;
use crate::world::Instant;
use serde_json::{Value, json};
use std::ops::Range;
use std::time::Duration;

#[derive(Default)]
pub struct Stage {
    /// The state as it was before.
    busy: bool,
    reading: Value,
    notice: Value,
    text: String,
    /// The same text as macOS counts it, and where it starts in its page.
    letters: Vec<u16>,
    start: usize,
    line: Line,
    /// A finished reading can be read again until then.
    rest_until: Option<Instant>,
    pub hovered: bool,
    ticking: bool,
    ticks: u32,
    /// What the window program was told last.
    told: Value,
    quiet_since: Option<Instant>,
    mark: Mark,
}

/// A caption: a few words of one paragraph.
#[derive(Clone, Debug, Default, PartialEq)]
struct Line {
    range: Range<usize>,
    words: Vec<Range<usize>>,
    now: Option<usize>,
}

/// What is marked in the other app.
#[derive(Default)]
struct Mark {
    asking: bool,
    /// How often in a row the other app did not say where a word is.
    misses: u32,
    word: Range<usize>,
    place: Option<Rect>,
    /// The piece whose boxes are drawn.
    piece: Range<usize>,
}

impl App {
    pub fn is_resting(&self) -> bool {
        self.stage.rest_until.is_some_and(|until| Instant::now() < until || self.stage.hovered)
    }

    /// Whether the words light up in the app they came from.
    fn is_in_place(&self) -> bool {
        self.hands.reading.is_some() && self.stage.mark.misses < 3
    }

    /// Whether the user should see something, or could need it in a moment.
    fn is_wanted(&self) -> bool {
        self.can_stop() || self.face.window.is_some() || self.core.settings().menu_bar
    }

    /// Looks at everything again after a change.
    pub fn refresh(&mut self) {
        let mut state = self.core.state();
        let text = state["text"].take();
        let text = text.as_str().unwrap_or_default();
        let (busy, reading) = (state["status"] != "idle", state["reading"].clone());
        let stage = &mut self.stage;
        if text != stage.text || reading != stage.reading {
            (stage.text, stage.letters) = (text.into(), text.encode_utf16().collect());
            (stage.line, stage.mark.piece, stage.mark.misses) = (Line::default(), 0..0, 0);
        }
        stage.start = state["from"].as_u64().unwrap_or(0) as usize;
        if stage.busy && !busy && !reading.is_null() {
            stage.rest_until = Some(Instant::now() + Duration::from_secs(4));
            app::after(4.1, App::refresh);
        } else if busy || reading.is_null() {
            stage.rest_until = None;
        }
        if state["notice"] != stage.notice && !state["notice"].is_null() {
            app::after(6.1, App::refresh);
        }
        (stage.busy, stage.reading, stage.notice) = (busy, reading, state["notice"].clone());

        if !busy && !self.is_resting() {
            self.clear_mark();
        }
        self.take_keys();
        self.show_state(state);
        if !std::mem::replace(&mut self.stage.ticking, true) {
            self.tick();
        }
    }

    /// How the practice sentence of the first launch went, once it is over:
    /// each word with its seconds, and the wait for the first sound.
    fn practised(&self, state: &Value) -> Option<Value> {
        let own = self.hands.reading.as_ref().is_some_and(|found| found.app == self.face.app);
        let word = |(letters, long): (Range<usize>, Duration)| {
            let letters = letters.start.checked_sub(self.stage.start)?..letters.end - self.stage.start;
            Some(json!({ "text": String::from_utf16_lossy(self.stage.letters.get(letters)?), "seconds": long.as_secs_f64() }))
        };
        let words = || self.core.reader.said().into_iter().filter_map(word).collect::<Vec<_>>();
        let is_over = own && self.is_resting() && !state["first_sound_ms"].is_null();
        is_over.then(|| json!({ "first_sound_ms": state["first_sound_ms"], "words": words() }))
    }

    /// Tells the window program what to show, starts it, or lets it go.
    fn show_state(&mut self, mut state: Value) {
        if self.is_wanted() {
            self.stage.quiet_since = None;
            self.start_face();
        } else if self.face.is_open() {
            // The windows and what they need stay as long as the voice.
            let rest = self.core.reader.timing.rest;
            let since = *self.stage.quiet_since.get_or_insert_with(|| {
                app::after(rest.as_secs_f64() + 0.1, App::refresh);
                Instant::now()
            });
            if since.elapsed() >= rest {
                self.stage.quiet_since = None;
                self.face.end();
            }
        }
        if !self.face.is_open() {
            return;
        }
        // One word can be taught; of longer texts only the caption is needed.
        let word = (state["size"] == "word").then(|| self.stage.text.clone());
        let practised = self.practised(&state);
        let hands = &self.hands;
        let missing = [(eyes::NO_TEXT_PERMISSION, "text"), (eyes::NO_SCREEN_PERMISSION, "screen")].into_iter().find(|m| state["notice"] == m.0);
        let more = json!({
            "one_word": word,
            // The permission that the notice is about.
            "missing": missing.map(|m| m.1),
            "may_see_text": self.may_see_text,
            "may_see_screen": self.may_see_screen,
            "login": self.login,
            "holding": hands.holding,
            "drawing": hands.drawing,
            "looking": hands.looking,
            "resting": self.is_resting(),
            "in_place": self.is_in_place(),
            "practised": practised,
            "picture": if hands.looking { Some(hands.place) } else { hands.reading.as_ref().and_then(|r| r.picture) },
        });
        if let (Value::Object(state), Value::Object(more)) = (&mut state, more) {
            state.extend(more);
            state.retain(|name, _| !matches!(name.as_str(), "word" | "first_sound_ms" | "first_sound_own_ms" | "text" | "ok"));
        }
        if state != self.stage.told {
            self.face.say(&json!({ "state": state }));
            self.stage.told = state;
        }
    }

    /// The window program is new and knows nothing yet.
    pub fn forget_told(&mut self) {
        let stage = &mut self.stage;
        (stage.told, stage.line.now, stage.mark.place) = (Value::Null, None, None);
        (stage.mark.word, stage.mark.piece) = (0..0, 0..0);
    }

    /// Follows the voice, 30 times a second while it speaks.
    fn tick(&mut self) {
        let now = self.core.reader.snapshot();
        if !matches!(now.status, Status::Starting | Status::Reading) {
            self.stage.ticking = false;
            return;
        }
        app::after(1.0 / 30.0, App::tick);
        self.stage.ticks += 1;
        let stage = &mut self.stage;
        let Some(word) = now.word.filter(|w| !w.is_empty() && w.start >= stage.start && w.end - stage.start <= stage.letters.len()) else { return };
        let at = word.start - stage.start;
        if !stage.line.range.contains(&at) {
            stage.line = find_line(&stage.letters, at);
        }
        let spoken = stage.line.words.iter().rposition(|w| w.start <= at);
        if spoken != stage.line.now {
            stage.line.now = spoken;
            let words: Vec<_> = stage.line.words.iter().map(|w| String::from_utf16_lossy(&stage.letters[w.clone()])).collect();
            self.face.say(&json!({ "line": words, "now": spoken }));
        }
        let piece = self.stage.start..self.stage.start + self.stage.letters.len();
        self.mark(word, piece);
    }

    fn clear_mark(&mut self) {
        if self.stage.mark.place.take().is_some() {
            self.face.say(&json!({ "mark": null }));
        }
        (self.stage.mark.word, self.stage.mark.piece) = (0..0, 0..0);
    }

    fn mark(&mut self, word: Range<usize>, piece: Range<usize>) {
        let Some(found) = self.hands.reading.clone() else { return self.clear_mark() };
        let mark = &mut self.stage.mark;
        // The other app is asked again now and then, because the user may scroll.
        if mark.asking || word == mark.word && piece == mark.piece && !self.stage.ticks.is_multiple_of(5) {
            return;
        }
        mark.asking = true;
        let (old, old_place, old_piece, unseen) = (mark.word.clone(), mark.place, mark.piece.clone(), self.unseen);
        EYES.run(move || {
            let shows = |spot: &Rect| found.view().is_none_or(|view| view.shared(spot).is_some()) && (unseen || eyes::is_showing(found.app, spot.middle()));
            let place = found.spot(&word).filter(shows);
            // The boxes move when the user scrolls, and more come into view while reading on.
            let moved = if word == old { place != old_place } else { found.block_of(word.start) != found.block_of(old.start) };
            let boxes = (place.is_some() && word != piece && (moved || piece != old_piece)).then(|| found.boxes(&piece, word.start));
            later(move |app| app.marked(word, piece, place, boxes));
        });
    }

    fn marked(&mut self, word: Range<usize>, piece: Range<usize>, place: Option<Rect>, boxes: Option<Vec<Rect>>) {
        let was_in_place = self.is_in_place();
        let mark = &mut self.stage.mark;
        mark.asking = false;
        mark.misses = if place.is_some() { 0 } else { mark.misses + 1 };
        if self.stage.reading.is_null() || !self.stage.notice.is_null() {
            return self.clear_mark();
        }
        let mark = &mut self.stage.mark;
        if let Some(spot) = place {
            let boxes = if word == piece { Some(vec![]) } else { boxes };
            if mark.place != place || boxes.is_some() {
                self.face.say(&json!({ "mark": { "word": spot, "boxes": boxes } }));
            }
            if boxes.is_some() {
                mark.piece = piece;
            }
            (mark.word, mark.place) = (word, place);
        } else if mark.misses >= 3 {
            self.clear_mark();
        }
        if self.is_in_place() != was_in_place {
            self.refresh();
        }
    }
}

/// A line of up to eight words of one paragraph, and not too wide.
fn find_line(letters: &[u16], at: usize) -> Line {
    let ends = |unit: &u16| matches!(*unit, 10 | 13 | 0x2029);
    let start = letters[..at].iter().rposition(ends).map_or(0, |i| i + 1);
    let end = letters[at..].iter().position(ends).map_or(letters.len(), |i| at + i);
    let mut line: Vec<Range<usize>> = Vec::new();
    let mut width = 0;
    let mut next = end;
    for word in words(letters, start..end) {
        // A web address can be longer than the screen is wide.
        let word = word.start..word.end.min(word.start + 60);
        if line.len() == 8 || width + word.len() > 70 && !line.is_empty() {
            if word.start > at {
                next = word.start;
                break;
            }
            line.clear();
            width = 0;
        }
        width += word.len() + 1;
        line.push(word);
    }
    let first = line.first().map_or(at, |w| w.start);
    Line { range: first..next.max(at + 1), words: line, now: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, at: usize) -> String {
        let letters: Vec<u16> = text.encode_utf16().collect();
        let line = find_line(&letters, at);
        assert!(line.range.contains(&at), "{line:?}");
        line.words.iter().map(|w| String::from_utf16_lossy(&letters[w.clone()])).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_caption_holds_a_few_words_of_one_paragraph() {
        let text = "Title\none two three four five six seven eight nine ten\nlast";
        assert_eq!(line(text, 0), "Title");
        assert_eq!(line(text, 6), "one two three four five six seven eight");
        let nine = text.find("nine").unwrap();
        assert_eq!([line(text, nine), line(text, nine + 5)], ["nine ten", "nine ten"]);
        assert_eq!(line(text, text.len() - 1), "last");
    }

    #[test]
    fn a_caption_is_never_wider_than_the_screen() {
        assert_eq!(line(&"x".repeat(500), 0).len(), 60);
        assert_eq!(line(&format!("{} a longer ending", "y".repeat(68)), 0), format!("{} a longer", "y".repeat(60)));
    }
}
