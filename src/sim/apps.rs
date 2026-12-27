//! Pretend apps with windows full of text, and the questions macOS lets others
//! ask about them. Every letter is 10 wide, and every line 20 high.

use super::{Mac, fibers, mac};
use crate::mac::{Point, Rect, Window};
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

pub const WIDE: f64 = 10.0;
pub const HIGH: f64 = 20.0;
pub const SHY: u64 = u64::MAX;

/// One element of a window.
#[derive(Default)]
pub struct Part {
    pub role: &'static str,
    pub detail: &'static str,
    pub text: Option<String>,
    pub frame: Rect,
    pub parts: Vec<Part>,
}

pub struct App {
    pub id: i32,
    pub frame: Rect,
    /// All elements in reading order, the window first, each with its parent.
    all: Vec<(Part, usize)>,
    pub focus: Option<usize>,
    /// What is selected in the element with the focus.
    pub selected: Range<usize>,
    /// It says nothing before this time. `SHY` is for one that must be asked to speak.
    pub speaks: Cell<u64>,
    /// How long it takes to speak once it is asked, in nanoseconds.
    pub wakes: Cell<u64>,
    /// How long one answer takes, in nanoseconds.
    pub delay: Cell<u64>,
    pub scrolled: Cell<f64>,
}

pub fn frame(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect { x, y, width, height }
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

impl App {
    pub fn new(window: Part, focus: impl Fn(&Part) -> bool, selected: &str) -> App {
        fn spread(part: Part, parent: usize, all: &mut Vec<(Part, usize)>) {
            let (at, mut part) = (all.len(), part);
            let parts = std::mem::take(&mut part.parts);
            all.push((part, parent));
            parts.into_iter().for_each(|part| spread(part, at, all));
        }
        let (frame, mut all) = (window.frame, vec![]);
        spread(window, 0, &mut all);
        let id = mac(Mac::number);
        let focus = all.iter().position(|(part, _)| focus(part));
        let mut app = App { id, frame, all, focus, selected: 0..0, speaks: Cell::new(0), wakes: Cell::new(0), delay: Cell::new(100_000), scrolled: Cell::new(0.0) };
        let text = focus.map(|at| app.text(at)).unwrap_or_default();
        if let Some(at) = String::from_utf16_lossy(&text).find(selected).filter(|_| !selected.is_empty()) {
            let start = String::from_utf16_lossy(&text)[..at].encode_utf16().count();
            app.selected = start..start + units(selected).len();
        }
        app
    }

    /// Takes as long as this app needs for an answer, and says whether that was in time.
    /// An app that is no longer busy answers what it was asked meanwhile.
    fn answers(&self) -> bool {
        const PATIENCE: u64 = 250_000_000;
        let start = fibers::now();
        loop {
            let left = (start + self.delay.get().min(PATIENCE)).saturating_sub(fibers::now());
            if left == 0 {
                break;
            }
            fibers::sleep(left.min(10_000_000));
        }
        let in_time = self.delay.get() <= PATIENCE;
        mac(|m| m.late += u32::from(!in_time));
        in_time
    }

    fn is_web(&self, at: usize) -> bool {
        self.all[at].0.role == "AXWebArea"
    }

    /// The texts inside an element, and where each begins in the text of all of them.
    fn pieces(&self, at: usize) -> Vec<(usize, usize)> {
        let is_inside = |i: usize| std::iter::successors(Some(i), |i| Some(self.all[*i].1)).take(20).any(|i| i == at);
        let mut end = 0;
        let mut last = None;
        let texts = (at..self.all.len()).filter(|i| self.all[*i].0.text.is_some() && is_inside(*i));
        texts
            .map(|i| {
                // Pieces of one paragraph belong together, others stand on lines of their own.
                let block = std::iter::successors(Some(self.all[i].1), |i| Some(self.all[*i].1)).find(|i| self.all[*i].0.role != "AXLink");
                let start = end + if last.is_some() && last != Some(block) { 2 } else { 0 };
                last = Some(block);
                end = start + units(self.all[i].0.text.as_deref().unwrap()).len();
                (i, start)
            })
            .collect()
    }

    fn text(&self, at: usize) -> Vec<u16> {
        let mut out = vec![];
        for (i, start) in self.pieces(at) {
            out.resize(start, 10);
            out.extend(units(self.all[i].0.text.as_deref().unwrap()));
        }
        out
    }

    /// Where the letters of one text are.
    fn places(&self, at: usize) -> Vec<Rect> {
        let part = &self.all[at].0;
        let (mut x, mut y) = (0.0, -self.scrolled.get());
        let letters = units(part.text.as_deref().unwrap_or_default());
        let place = |unit: &u16| {
            if x + WIDE > part.frame.width {
                (x, y) = (0.0, y + HIGH);
            }
            let here = frame(part.frame.x + x, part.frame.y + y, WIDE, HIGH);
            (x, y) = if *unit == 10 { (0.0, y + HIGH) } else { (x + WIDE, y) };
            here
        };
        letters.iter().map(place).collect()
    }

    /// Where some letters are, counted in the text of an element.
    fn spot(&self, at: usize, letters: &Range<usize>) -> Option<Rect> {
        let one = |(i, start): (usize, usize)| {
            let places = self.places(i);
            let end = start + places.len();
            let part = letters.start.max(start)..letters.end.min(end);
            (part.start < part.end).then(|| places[part.start - start..part.end - start].iter().copied().reduce(|a, b| a.union(&b))).flatten()
        };
        self.pieces(at).into_iter().filter_map(one).reduce(|a, b| a.union(&b))
    }

    /// The first place of some words, for tests that point at them.
    pub fn place_of(&self, words: &str) -> Point {
        let text = String::from_utf16_lossy(&self.text(0));
        let at = text[..text.find(words).unwrap()].encode_utf16().count();
        self.spot(0, &(at..at + 1)).unwrap().middle()
    }

    fn frame_of(&self, at: usize) -> Rect {
        let part = &self.all[at].0;
        Rect { y: part.frame.y - if part.role == "AXStaticText" { self.scrolled.get() } else { 0.0 }, ..part.frame }
    }
}

/// The windows on the screen, the front one first.
pub fn windows() -> Vec<Window> {
    mac(|m| m.apps.iter().map(|app| Window { number: i64::from(app.id) * 10, app: app.id, frame: app.frame }).collect())
}

#[derive(Clone, Debug)]
pub enum Ref {
    Letters(Arc<[u16]>),
    Number(usize),
    List(Vec<Ref>),
    Span(Range<usize>),
    Spot(Point),
    Place(Rect),
    Whole(i32),
    /// An element of an app.
    Element(i32, usize),
    /// Letters of the text of an element.
    Marks(usize, Range<usize>),
}
impl Ref {
    pub fn from_text(text: &str) -> Self {
        Ref::Letters(units(text).into())
    }
    pub fn from_number(value: usize) -> Self {
        Ref::Number(value)
    }
    pub fn from_list(values: &[&Ref]) -> Self {
        Ref::List(values.iter().map(|v| (*v).clone()).collect())
    }
    pub fn from_range(range: &Range<usize>) -> Option<Self> {
        Some(Ref::Span(range.clone()))
    }
    pub fn from_point(point: Point) -> Option<Self> {
        Some(Ref::Spot(point))
    }
    pub fn letters(&self) -> Option<Vec<u16>> {
        if let Ref::Letters(letters) = self { Some(letters.to_vec()) } else { None }
    }
    pub fn text(&self) -> Option<String> {
        self.letters().map(|l| String::from_utf16_lossy(&l))
    }
    pub fn number(&self) -> Option<i64> {
        if let Ref::Number(number) = self { Some(*number as i64) } else { None }
    }
    pub fn list(&self) -> Vec<Ref> {
        if let Ref::List(list) = self { list.clone() } else { vec![] }
    }
    pub fn rect(&self) -> Option<Rect> {
        if let Ref::Place(rect) = self { Some(*rect) } else { None }
    }
    pub fn range(&self) -> Option<Range<usize>> {
        if let Ref::Span(range) = self { Some(range.clone()) } else { None }
    }
    pub fn element(self) -> Option<Ref> {
        matches!(self, Ref::Element(..) | Ref::Whole(_)).then_some(self)
    }
    pub fn app(app: i32) -> Ref {
        Ref::Whole(app)
    }
    pub fn owner(&self) -> i32 {
        if let Ref::Element(app, _) | Ref::Whole(app) = self { *app } else { 0 }
    }

    /// Asks an app, which answers after its delay, or not at all if that takes too long.
    fn question<T>(&self, answer: impl FnOnce(&Rc<App>) -> Option<T>) -> Option<T> {
        let app = mac(|m| m.apps.iter().find(|app| app.id == self.owner()).cloned())?;
        app.answers().then(|| answer(&app))?
    }

    fn value(&self, app: &App, name: &str) -> Option<Ref> {
        let part = |i| Ref::Element(app.id, i);
        let Ref::Whole(_) = self else {
            let Ref::Element(_, at) = *self else { return None };
            let (this, parent) = &app.all[at];
            let has_focus = app.focus == Some(at) && !app.selected.is_empty();
            return match name {
                "AXRole" => Some(Ref::from_text(this.role)),
                "AXSubrole" => (!this.detail.is_empty()).then_some(Ref::from_text(this.detail)),
                "AXValue" => this.text.as_deref().map(Ref::from_text),
                "AXChildren" => Some(Ref::List((at + 1..app.all.len()).filter(|i| app.all[*i].1 == at).map(part).collect())),
                "AXFrame" => Some(Ref::Place(app.frame_of(at))),
                "AXParent" if at > 0 => Some(part(*parent)),
                "AXParent" => Some(Ref::Whole(app.id)),
                "AXSelectedTextMarkerRange" if has_focus && app.is_web(at) => Some(Ref::Marks(at, app.selected.clone())),
                "AXSelectedText" if has_focus && !app.is_web(at) => Some(Ref::Letters(app.text(at)[app.selected.clone()].into())),
                "AXSelectedTextRange" if has_focus && !app.is_web(at) => Some(Ref::Span(app.selected.clone())),
                _ => None,
            };
        };
        match name {
            _ if fibers::now() < app.speaks.get() => None,
            "AXFocusedUIElement" => app.focus.map(part),
            "AXFocusedWindow" => Some(part(0)),
            "AXWindows" => Some(Ref::List(vec![part(0)])),
            _ => None,
        }
    }

    pub fn get(&self, name: &str) -> Option<Ref> {
        self.question(|app| self.value(app, name))
    }
    pub fn get_all(&self, names: &Ref) -> Vec<Ref> {
        let one = |app: &App, name: &Ref| self.value(app, &name.text().unwrap()).unwrap_or(Ref::Number(0));
        self.question(|app| Some(names.list().iter().map(|name| one(app, name)).collect())).unwrap_or_default()
    }
    pub fn ask(&self, name: &str, about: &Ref) -> Option<Ref> {
        let Ref::Element(_, at) = *self else { return None };
        self.question(|app| {
            let is_web = app.is_web(at);
            match (name, about) {
                ("AXBoundsForRange", Ref::Span(letters)) if !is_web => app.spot(at, letters).map(Ref::Place),
                ("AXRangeForPosition", Ref::Spot(place)) if !is_web => {
                    let letter = app.places(at).iter().position(|spot| spot.holds(*place))?;
                    Some(Ref::Span(letter..letter + 1))
                }
                ("AXIndexForTextMarker", Ref::Marks(_, letters)) => Some(Ref::Number(letters.start)),
                ("AXTextMarkerForIndex", Ref::Number(letter)) => Some(Ref::Marks(at, *letter..*letter)),
                ("AXTextMarkerRangeForUnorderedTextMarkers", Ref::List(two)) => match &two[..] {
                    [Ref::Marks(_, a), Ref::Marks(_, b)] => Some(Ref::Marks(at, a.start.min(b.start)..a.start.max(b.start))),
                    _ => None,
                },
                ("AXStringForTextMarkerRange", Ref::Marks(at, letters)) => Some(Ref::Letters(app.text(*at).get(letters.clone())?.into())),
                ("AXBoundsForTextMarkerRange", Ref::Marks(at, letters)) => app.spot(*at, letters).map(Ref::Place),
                ("AXStartTextMarkerForTextMarkerRange", Ref::Marks(at, letters)) => Some(Ref::Marks(*at, letters.start..letters.start)),
                _ => None,
            }
        })
    }
    pub fn turn_on(&self, name: &str) -> bool {
        let app = self.owner();
        name == "AXManualAccessibility" && mac(|m| m.speak_up(app))
    }
    pub fn hit(place: Point, only: Option<i32>) -> Option<Ref> {
        let app = mac(|m| m.apps.iter().find(|app| only.map_or(app.frame.holds(place), |only| app.id == only)).cloned())?;
        app.answers().then_some(())?;
        let inside = |i: &usize| app.frame_of(*i).holds(place);
        (0..app.all.len()).rfind(inside).map(|i| Ref::Element(app.id, i))
    }
}
