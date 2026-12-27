//! Reads the text in other apps' windows through the accessibility interface.
//! It can be slow when another app is slow, so it never runs on the main thread.

use crate::mac::{self, Point, Rect, Ref};
use crate::world::{Instant, Mutex, Once, thread};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

/// Something the user should be told instead of silence.
pub const NO_TEXT_PERMISSION: &str = "InfoTransfer needs your permission to see text.";
pub const NO_SCREEN_PERMISSION: &str = "InfoTransfer needs your permission to see the screen.";
pub const PASSWORD: &str = "Passwords are never read aloud.";
pub const NOTHING: &str = "There is no text to read here.";
pub const EMPTY_BOX: &str = "There is no text in that box.";
pub const NO_PICTURE: &str = "The picture could not be read. Try again.";

/// How long a user waits for a busy Mac before hearing that there is nothing.
const PATIENCE: Duration = Duration::from_millis(1200);
/// How long an app may take to answer one question.
pub const ANSWER: Duration = Duration::from_millis(250);

type Refusal = &'static str;

/// Text found on the screen. Its letters are counted in UTF-16 units.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub text: Vec<u16>,
    pub blocks: Vec<Block>,
    pub app: i32,
    /// The user pointed at this letter instead of selecting.
    pub at: Option<usize>,
    /// Whether this is all there is, or `page` can find more.
    pub whole: bool,
    /// The part of the window that shows the text; the rest is scrolled away.
    view: Option<Ref>,
    /// A place in the picture that the text was read from.
    pub picture: Option<Point>,
}

/// A paragraph, and where it is.
#[derive(Clone, Debug)]
pub struct Block {
    pub letters: Range<usize>,
    head: bool,
    place: Place,
}

/// How to ask where letters are right now.
#[derive(Clone, Debug)]
enum Place {
    Unknown,
    /// The letters of one element, from a number on.
    Letters(Ref, Range<usize>),
    /// A selection in a web page, and where it starts.
    Marked { page: Ref, all: Ref, start: Ref, text: Vec<u16> },
    /// Pieces of one line of text, each an element of its own.
    Pieces(Vec<(Range<usize>, Ref)>),
    /// Letters that stay where they were seen.
    Still(Still),
}

/// A paragraph seen in a picture or in our own window.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Still {
    text: String,
    frame: Rect,
    words: Vec<StillWord>,
    is_head: bool,
}

#[derive(Clone, Debug, Deserialize)]
struct StillWord {
    from: usize,
    length: usize,
    place: Rect,
}

fn blank(text: &[u16]) -> bool {
    char::decode_utf16(text.iter().copied()).all(|c| c.is_ok_and(char::is_whitespace))
}

fn is_space(unit: u16) -> bool {
    char::from_u32(unit.into()).is_some_and(char::is_whitespace)
}

/// The words in a part of a text.
pub fn words(text: &[u16], part: Range<usize>) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (at, unit) in text.iter().enumerate().take(part.end).skip(part.start) {
        match out.last_mut() {
            _ if is_space(*unit) => {}
            Some(last) if last.end == at => last.end += 1,
            _ => out.push(at..at + 1),
        }
    }
    out
}

impl Block {
    fn frame(&self) -> Option<Rect> {
        match &self.place {
            Place::Unknown => None,
            Place::Letters(element, letters) => bounds(element, letters),
            Place::Marked { page, all, .. } => page.ask("AXBoundsForTextMarkerRange", all)?.rect(),
            Place::Pieces(pieces) => pieces.iter().filter_map(|(_, e)| e.get("AXFrame")?.rect()).reduce(|all, one| all.union(&one)),
            Place::Still(still) => Some(still.frame),
        }
    }

    /// Where some letters are, counted from the start of the block.
    fn spot(&self, part: &Range<usize>) -> Option<Rect> {
        match &self.place {
            Place::Unknown => None,
            Place::Letters(element, letters) => bounds(element, &(letters.start + part.start..letters.start + part.end)),
            Place::Marked { page, start, text, .. } => marked_bounds(page, start, part, text.get(part.clone())?),
            Place::Pieces(pieces) => {
                let (letters, element) = pieces.iter().rev().find(|(letters, _)| letters.start <= part.start)?;
                (part.end <= letters.end).then_some(())?;
                piece_bounds(element, &(part.start - letters.start..part.end - letters.start))
            }
            Place::Still(still) => still.words.iter().find(|w| (w.from..w.from + w.length).contains(&part.start)).map(|w| w.place),
        }
    }
}

impl Found {
    fn new(text: Vec<u16>, app: i32, head: bool, place: Place) -> Self {
        let blocks = vec![Block { letters: 0..text.len(), head, place }];
        Found { text, blocks, app, ..Default::default() }
    }

    /// Text that was seen, with the place of every word.
    pub fn still(seen: Vec<Still>, app: i32) -> Option<Self> {
        let picture = seen.first().map(|s| s.frame.middle());
        let parts = seen.into_iter().map(|s| Found::new(s.text.encode_utf16().collect(), app, s.is_head, Place::Still(s)));
        let mut found = Found::join(parts.collect())?;
        (found.whole, found.picture) = (true, picture);
        Some(found)
    }

    fn join(parts: Vec<Found>) -> Option<Self> {
        let mut parts = parts.into_iter();
        let mut all = parts.next()?;
        for part in parts {
            all.text.extend([10, 10]);
            let start = all.text.len();
            all.text.extend(part.text);
            all.blocks.extend(part.blocks.into_iter().map(|b| Block { letters: b.letters.start + start..b.letters.end + start, ..b }));
        }
        Some(all)
    }

    /// The request that reads this.
    pub fn request(&self, size: &Value) -> Value {
        let heads: Vec<usize> = self.blocks.iter().filter(|b| b.head).map(|b| b.letters.start).collect();
        let mut out = json!({ "text": String::from_utf16_lossy(&self.text), "whole": self.whole, "heads": heads });
        if let Some(at) = self.at {
            (out["at"], out["size"]) = (json!(at), size.clone());
        }
        out
    }

    pub fn block_of(&self, letter: usize) -> Option<usize> {
        self.blocks.iter().rposition(|b| b.letters.start <= letter)
    }

    pub fn spot(&self, part: &Range<usize>) -> Option<Rect> {
        let block = &self.blocks[self.block_of(part.start)?];
        let start = block.letters.start;
        (part.end <= block.letters.end).then(|| block.spot(&(part.start - start..part.end - start)))?
    }

    pub fn view(&self) -> Option<Rect> {
        self.view.as_ref()?.get("AXFrame")?.rect()
    }

    /// The word of a block at a place on the screen, found in a few questions.
    pub fn letter(&self, [x, y]: Point, block: usize) -> usize {
        let words = words(&self.text, self.blocks[block].letters.clone());
        let (mut low, mut high) = (0, words.len());
        while low + 1 < high {
            let middle = (low + high) / 2;
            let Some(spot) = self.spot(&words[middle]) else { break };
            if y > spot.bottom() || y > spot.y && x >= spot.x { low = middle } else { high = middle }
        }
        words.get(low).unwrap_or(&self.blocks[block].letters).start
    }

    /// The paragraph seen at a place, with some room around it.
    pub fn block_at(&self, place: Point, room: f64) -> Option<usize> {
        self.blocks.iter().position(|b| b.frame().is_some_and(|f| f.wider(room).holds(place)))
    }

    /// Where a piece of the text is, around one of its letters: whole
    /// paragraphs as one box, parts of one line by line.
    pub fn boxes(&self, piece: &Range<usize>, letter: usize) -> Vec<Rect> {
        let Some(middle) = self.block_of(letter) else { return vec![] };
        let view = self.view();
        let mut out: Vec<Rect> = Vec::new();
        let mut add = |block: &Block| {
            let part = piece.start.max(block.letters.start)..piece.end.min(block.letters.end);
            if part.is_empty() {
                return false;
            }
            if part == block.letters {
                let frame = block.frame().and_then(|f| view.map_or(Some(f), |view| f.shared(&view)));
                out.extend(frame);
                return frame.is_some();
            }
            for spot in words(&self.text, part).iter().take(200).filter_map(|w| self.spot(w)) {
                if view.is_some_and(|view| view.shared(&spot).is_none()) {
                    continue;
                }
                match out.last_mut() {
                    Some(last) if (last.middle()[1] - spot.middle()[1]).abs() < spot.height / 2.0 => *last = last.union(&spot),
                    _ => out.push(spot),
                }
            }
            true
        };
        let _ = self.blocks[middle..].iter().all(&mut add);
        let _ = self.blocks[..middle].iter().rev().all(&mut add);
        out
    }

    /// Everything around this text, once more, with this text's place in it.
    pub fn page(&self) -> Option<Found> {
        let block = self.blocks.first().filter(|b| !self.whole && !matches!(b.place, Place::Unknown))?;
        if let Place::Letters(element, letters) = &block.place {
            let node = Node::look(element);
            if node.is_editor() {
                return editor(element, &node, self.app, letters.start);
            }
        }
        page(self.app, block.frame())
    }
}

// MARK: Questions

fn bounds(element: &Ref, letters: &Range<usize>) -> Option<Rect> {
    element.ask("AXBoundsForRange", &Ref::from_range(letters)?)?.rect()
}

/// The same for web pages, which number their letters with markers. The
/// letters found must be the letters asked for; otherwise there is no place.
fn marked_bounds(page: &Ref, start: &Ref, part: &Range<usize>, expected: &[u16]) -> Option<Rect> {
    let first = page.ask("AXIndexForTextMarker", start)?.number()? as usize;
    let marker = |at: usize| page.ask("AXTextMarkerForIndex", &Ref::from_number(first + at));
    let span = page.ask("AXTextMarkerRangeForUnorderedTextMarkers", &Ref::from_list(&[&marker(part.start)?, &marker(part.end)?]))?;
    (page.ask("AXStringForTextMarkerRange", &span)?.letters()? == expected).then_some(())?;
    page.ask("AXBoundsForTextMarkerRange", &span)?.rect()
}

/// Letters inside one piece of text, by number or by marker.
fn piece_bounds(element: &Ref, part: &Range<usize>) -> Option<Rect> {
    bounds(element, part).or_else(|| {
        let all = element.ask("AXTextMarkerRangeForUIElement", element)?;
        let start = element.ask("AXStartTextMarkerForTextMarkerRange", &all)?;
        let text = element.get("AXValue")?.letters()?;
        marked_bounds(element, &start, part, text.get(part.clone())?)
    })
}

#[derive(Default)]
struct Node {
    role: String,
    detail: String,
    text: Option<Vec<u16>>,
    children: Vec<Ref>,
    frame: Option<Rect>,
}

impl Node {
    fn look(element: &Ref) -> Node {
        thread_local!(static NAMES: Ref = {
            let names = ["AXRole", "AXSubrole", "AXValue", "AXChildren", "AXFrame"].map(Ref::from_text);
            Ref::from_list(&names.each_ref())
        });
        let mut all = NAMES.with(|names| element.get_all(names)).into_iter();
        let mut next = || all.next();
        let mut text = || next()?.letters();
        let (role, detail, value) = (text(), text(), text());
        let plain = |letters: Option<Vec<u16>>| letters.map(|l| String::from_utf16_lossy(&l)).unwrap_or_default();
        Node {
            role: plain(role),
            detail: plain(detail),
            text: value,
            children: next().map(|c| c.list().into_iter().filter_map(Ref::element).collect()).unwrap_or_default(),
            frame: next().and_then(|f| f.rect()),
        }
    }
    fn is_text(&self) -> bool {
        self.role == "AXStaticText"
    }
    /// Part of a line of text rather than a block of its own.
    fn is_inline(&self) -> bool {
        self.is_text() || self.role == "AXLink" || self.detail.ends_with("StyleGroup")
    }
    fn is_editor(&self) -> bool {
        matches!(self.role.as_str(), "AXTextArea" | "AXTextField" | "AXComboBox")
    }
    fn is_secret(&self) -> bool {
        self.detail == "AXSecureTextField"
    }
}

fn parent(element: &Ref) -> Option<Ref> {
    element.get("AXParent")?.element()
}

// MARK: Patience

/// The user's wish to hear a text, for as long as it takes to find it.
#[derive(Clone)]
pub struct Search {
    pub app: i32,
    since: Instant,
    /// Nothing else is tried when an app has no selection.
    is_last: bool,
    is_wanted: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl Search {
    pub fn new(app: i32, is_last: bool, is_wanted: impl Fn() -> bool + Send + Sync + 'static) -> Search {
        Search { app, since: Instant::now(), is_last, is_wanted: Arc::new(is_wanted) }
    }
    pub fn last(&self) -> Search {
        Search { is_last: true, ..self.clone() }
    }

    /// Whether to try once more, after a short rest.
    fn goes_on(&self, limit: Duration) -> bool {
        let goes_on = self.since.elapsed() < limit && (self.is_wanted)();
        if goes_on {
            thread::sleep(Duration::from_millis(25));
        }
        goes_on
    }

    /// An app on a busy Mac may miss its time to answer, which does not mean
    /// that it has no text. An app that did answer is not asked again.
    fn patiently(&self, find: impl Fn() -> Result<Option<Found>, Refusal>) -> Result<Option<Found>, Refusal> {
        loop {
            let late = mac::late();
            let found = find();
            // The last question may take a quarter of a second more.
            if !matches!(found, Ok(None)) || mac::late() == late || !self.goes_on(PATIENCE.saturating_sub(ANSWER)) {
                return found;
            }
        }
    }
}

// MARK: The selection

pub fn selection(search: &Search) -> Result<Option<Found>, Refusal> {
    search.patiently(|| selected_in(search))
}

fn selected_in(search: &Search) -> Result<Option<Found>, Refusal> {
    if !mac::may_see_text() {
        return Err(NO_TEXT_PERMISSION);
    }
    let app = search.app;
    let root = Ref::app(app);
    // Some web pages have a selection without saying that they have the focus.
    let focus = || root.get("AXFocusedUIElement").and_then(Ref::element).or_else(|| web_page(&window(&root)?));
    let late = mac::late();
    let mut focused = focus();
    if focused.is_none() && mac::late() == late {
        // Apps built on Chromium stay silent until they are asked to speak. Some
        // say that they do not know this switch, and use it; those get one wait.
        static ASKED: Once<Arc<Mutex<BTreeMap<i32, Instant>>>> = Once::new();
        let first = ASKED.get_or_init(Arc::default).lock().map_or(search.since, |mut asked| *asked.entry(app).or_insert_with(Instant::now));
        let limit = match (root.turn_on("AXManualAccessibility"), first >= search.since) {
            // Only the message that there is nothing has to wait this long.
            (_, true) if search.is_last => PATIENCE,
            (false, false) => Duration::ZERO,
            _ => Duration::from_millis(300),
        };
        while focused.is_none() && mac::late() == late && search.goes_on(limit) {
            focused = focus();
        }
    }
    let Some(focused) = focused else { return Ok(None) };
    let late = mac::late();
    if Node::look(&focused).is_secret() {
        return Err(PASSWORD);
    }
    // Whoever does not say what it is may be a password.
    if mac::late() > late {
        return Ok(None);
    }
    Ok(std::iter::successors(Some(focused), parent).take(12).find_map(|element| selected(element, app)))
}

/// What is selected in one element.
fn selected(page: Ref, app: i32) -> Option<Found> {
    let full = |text: &Vec<u16>| !blank(text);
    if let Some(all) = page.get("AXSelectedTextMarkerRange")
        && let Some(text) = page.ask("AXStringForTextMarkerRange", &all).and_then(|t| t.letters()).filter(full)
    {
        let start = page.ask("AXStartTextMarkerForTextMarkerRange", &all).unwrap_or_else(|| all.clone());
        let view = view_around(&page);
        let place = Place::Marked { page, all, start, text: text.clone() };
        return Some(Found { view, ..Found::new(text, app, false, place) });
    }
    let text = page.get("AXSelectedText")?.letters().filter(full)?;
    let Some(letters) = page.get("AXSelectedTextRange").and_then(|r| r.range()) else {
        return Some(Found::new(text, app, false, Place::Unknown));
    };
    Some(Found { view: view_around(&page), ..Found::new(text, app, false, Place::Letters(page, letters)) })
}

// MARK: Blocks of text

/// Whether an app is what the user sees at a place.
pub fn is_showing(app: i32, place: Point) -> bool {
    Ref::hit(place, None).is_some_and(|hit| hit.owner() == app)
}

/// The paragraph at a place on the screen, of one app or of the one in front there.
pub fn block(place: Point, only: Option<i32>, exactly: bool, search: &Search) -> Result<Option<Found>, Refusal> {
    search.patiently(|| block_at(place, only, exactly))
}

fn block_at(place: Point, only: Option<i32>, exactly: bool) -> Result<Option<Found>, Refusal> {
    if !mac::may_see_text() {
        return Err(NO_TEXT_PERMISSION);
    }
    let Some(mut hit) = Ref::hit(place, only).or_else(|| window(&Ref::app(only?))) else { return Ok(None) };
    let (app, mut node) = (hit.owner(), Node::look(&hit));
    // Some apps answer with a whole pane; its text is further in.
    for _ in 0..40 {
        if node.is_inline() || node.is_editor() {
            break;
        }
        let mut inner = node.children.iter().take(100).map(|c| (c.clone(), Node::look(c)));
        let Some(next) = inner.rfind(|(_, n)| n.frame.is_some_and(|f| f.holds(place))) else { break };
        (hit, node) = next;
    }
    if node.is_secret() {
        return Err(PASSWORD);
    }
    if node.is_editor() {
        let letter = Ref::from_point(place).and_then(|p| hit.ask("AXRangeForPosition", &p)?.range());
        return Ok(editor(&hit, &node, app, letter.map_or(0, |l| l.start)));
    }
    // Climb out of links and bold words to the block that holds the line.
    for _ in 0..6 {
        let Some(outer) = parent(&hit).filter(|_| node.is_inline()) else { break };
        (node, hit) = (Node::look(&outer), outer);
    }
    let mut walk = Walk::new(app, 400);
    walk.go(&hit, &node, 0);
    let Some(mut found) = walk.found.into_iter().find(|f| f.block_at(place, 4.0) == Some(0)) else { return Ok(None) };
    found.at = Some(if exactly { found.letter(place, 0) } else { 0 });
    found.view = view_around(&hit);
    Ok(Some(found))
}

/// All text of an editor, with its lines as they are.
fn editor(element: &Ref, node: &Node, app: i32, at: usize) -> Option<Found> {
    const RETURN: u16 = 13;
    const PARAGRAPH: u16 = 0x2029;
    let text = node.text.clone().filter(|t| !blank(t))?;
    let mut start = 0;
    let mut blocks = Vec::new();
    for line in text.split(|unit| matches!(*unit, 10 | RETURN | PARAGRAPH)) {
        let letters = start..start + line.len();
        start = letters.end + 1;
        if !line.is_empty() && blocks.len() < 20_000 {
            blocks.push(Block { letters: letters.clone(), head: false, place: Place::Letters(element.clone(), letters) });
        }
    }
    Some(Found { text, blocks, app, at: Some(at), whole: true, view: view_around(element), picture: None })
}

/// The nearest part of a window that scrolls, or that holds a web page.
fn view_around(element: &Ref) -> Option<Ref> {
    let mut web = None;
    for here in std::iter::successors(Some(element.clone()), parent).take(40) {
        match here.get("AXRole")?.text()?.as_str() {
            "AXWindow" => break,
            "AXScrollArea" => return Some(here),
            "AXWebArea" => web = Some(here),
            _ => {}
        }
    }
    web
}

/// Collects the paragraphs of a window in reading order.
struct Walk {
    app: i32,
    limit: i32,
    found: Vec<Found>,
    head: bool,
    ends: Instant,
}

const SKIPPED: [&str; 11] = [
    "AXMenuBar", "AXToolbar", "AXButton", "AXScrollBar", "AXPopUpButton", "AXMenuButton", "AXCheckBox", "AXRadioButton", "AXSlider", "AXSplitter", "AXMenu",
];

type Line = Vec<(Ref, Node)>;

impl Walk {
    fn new(app: i32, limit: i32) -> Self {
        Walk { app, limit, found: vec![], head: false, ends: Instant::now() + Duration::from_millis(1500) }
    }

    fn go(&mut self, element: &Ref, node: &Node, depth: usize) {
        if self.limit <= 0 || depth >= 60 || Instant::now() >= self.ends {
            return;
        }
        if node.is_text() {
            return self.flush(&mut vec![(element.clone(), Node::look(element))]);
        }
        if node.is_editor() {
            if node.role == "AXTextArea" {
                self.found.extend(editor(element, node, self.app, 0));
            }
            return;
        }
        self.head = node.role == "AXHeading";
        let mut line = Line::new();
        for child in &node.children {
            self.limit -= 1;
            let inner = Node::look(child);
            if inner.is_inline() {
                let mut words = Line::new();
                self.words(child.clone(), inner, 0, &mut words);
                for word in words {
                    // Labels below each other are not one paragraph; a line that wraps overlaps.
                    if let (Some(last), Some(next)) = (line.last().and_then(|l| l.1.frame), word.1.frame)
                        && (next.y > last.bottom() - 3.0 || next.x > last.right() + 40.0)
                    {
                        self.flush(&mut line);
                    }
                    line.push(word);
                }
            } else if !SKIPPED.contains(&inner.role.as_str()) {
                self.flush(&mut line);
                self.go(child, &inner, depth + 1);
                self.head = false;
            }
        }
        self.flush(&mut line);
    }

    fn words(&mut self, element: Ref, node: Node, depth: usize, out: &mut Line) {
        if node.is_text() {
            out.push((element, node));
        } else if depth < 4 {
            for child in node.children {
                self.limit -= 1;
                let inner = Node::look(&child);
                self.words(child, inner, depth + 1, out);
            }
        }
    }

    /// Ends a paragraph.
    fn flush(&mut self, line: &mut Line) {
        let (mut text, mut pieces) = (Vec::new(), Vec::new());
        for (element, node) in line.drain(..) {
            if let Some(letters) = node.text {
                pieces.push((text.len()..text.len() + letters.len(), element));
                text.extend(letters);
            }
        }
        if !blank(&text) {
            self.found.push(Found::new(text, self.app, self.head, Place::Pieces(pieces)));
        }
    }
}

/// All the text in the front window of an app. `at` is where the text begins
/// that is inside `frame` now.
fn page(app: i32, frame: Option<Rect>) -> Option<Found> {
    let window = window(&Ref::app(app))?;
    let page = web_page(&window).unwrap_or(window);
    let mut walk = Walk::new(app, 5000);
    walk.go(&page, &Node::look(&page), 0);
    let mut found = Found::join(walk.found)?;
    let first = frame.and_then(|frame| found.blocks.iter().find(|b| b.frame().is_some_and(|f| f.shared(&frame).is_some())));
    (found.at, found.whole) = (first.map(|b| b.letters.start), true);
    found.view = view_around(&page);
    Some(found)
}

fn window(app: &Ref) -> Option<Ref> {
    let late = mac::late();
    let focused = app.get("AXFocusedWindow").and_then(Ref::element);
    if focused.is_some() || mac::late() > late {
        return focused;
    }
    app.get("AXWindows")?.list().into_iter().next()?.element()
}

fn web_page(window: &Ref) -> Option<Ref> {
    let mut row = vec![window.clone()];
    for _ in 0..14 {
        let mut next = Vec::new();
        for element in row.into_iter().take(60) {
            let node = Node::look(&element);
            if node.role == "AXWebArea" {
                return Some(element);
            }
            next.extend(node.children.into_iter().take(40));
        }
        row = next;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two lines of three words, each word 50 wide and 20 tall.
    fn seen() -> Found {
        let words = |from: usize, y: f64| {
            (0..3).map(move |i| StillWord { from: from + i * 4, length: 3, place: Rect { x: 100.0 + 60.0 * i as f64, y, width: 50.0, height: 20.0 } })
        };
        let still = Still {
            text: "one two six ten add odd".into(),
            frame: Rect { x: 100.0, y: 10.0, width: 170.0, height: 50.0 },
            words: words(0, 10.0).chain(words(12, 40.0)).collect(),
            is_head: false,
        };
        let head = Still { text: "Title".into(), frame: Rect { x: 100.0, y: -40.0, width: 80.0, height: 30.0 }, words: vec![], is_head: true };
        Found::still(vec![head, still], 7).unwrap()
    }

    #[test]
    fn a_place_on_the_screen_finds_its_word() {
        let found = seen();
        assert_eq!(found.block_at([165.0, 15.0], 0.0), Some(1));
        let word = |x, y| {
            let at = found.letter([x, y], 1);
            String::from_utf16_lossy(&found.text[at..at + 3])
        };
        assert_eq!([word(110.0, 15.0), word(170.0, 15.0), word(105.0, 50.0), word(250.0, 50.0)], ["one", "two", "ten", "odd"]);
    }

    #[test]
    fn parts_of_a_paragraph_are_marked_line_by_line_and_whole_ones_as_one_box() {
        let found = seen();
        let line = |y| Rect { x: 100.0, y, width: 170.0, height: 20.0 };
        assert_eq!(found.boxes(&(7..26), 7), [line(10.0), Rect { width: 110.0, ..line(40.0) }]);
        assert_eq!(found.boxes(&(0..30), 7).len(), 2, "the paragraph and its title");
    }

    #[test]
    fn a_request_says_where_the_headings_are() {
        let request = Found { at: Some(7), ..seen() }.request(&json!("page"));
        assert_eq!((&request["heads"], &request["at"], &request["size"]), (&json!([0]), &json!(7), &json!("page")));
        assert_eq!(request["text"], "Title\n\none two six ten add odd");
    }

    #[test]
    fn words_end_at_any_space() {
        let text: Vec<u16> = " a\u{a0}bc\n🌸d ".encode_utf16().collect();
        assert_eq!(words(&text, 0..text.len()), [1..2, 3..5, 6..9]);
        assert_eq!(words(&text, 4..7), [4..5, 6..7]);
    }
}
