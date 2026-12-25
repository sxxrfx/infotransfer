//! How much of a page to read, from one word to all of it. Places inside a
//! text are byte offsets here; macOS counts UTF-16 units, so both are offered.

use crate::text::{Part, length16, paragraphs, sentence_ends, split, trim};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Word,
    Sentence,
    #[default]
    Paragraph,
    Section,
    Page,
}

/// The byte offset of a place that is counted in UTF-16 units.
pub fn byte_at(text: &str, at16: usize) -> usize {
    let mut seen = 0;
    let found = text.char_indices().find(|(_, c)| {
        seen += c.len_utf16();
        seen > at16
    });
    found.map_or(text.len(), |(at, _)| at)
}

/// A stretch of a text that is read as one.
#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    pub text: Arc<str>,
    pub range: Range<usize>,
}

impl Passage {
    pub fn all(text: &str) -> Self {
        Passage { text: text.into(), range: 0..text.len() }
    }
    pub fn as_str(&self) -> &str {
        &self.text[self.range.clone()]
    }
    pub fn start16(&self) -> usize {
        length16(&self.text[..self.range.start])
    }
    /// The parts to say, from one byte offset on.
    pub fn parts(&self, from: usize) -> Vec<Part> {
        let from = from.clamp(self.range.start, self.range.end);
        let before = length16(&self.text[..from]);
        let mut parts = split(&self.text[from..self.range.end]);
        for part in &mut parts {
            part.range = part.range.start + from..part.range.end + from;
            part.start16 += before;
        }
        parts
    }
}

/// A text and where its headings are.
#[derive(Clone, Debug)]
pub struct Page {
    pub text: Arc<str>,
    /// Where each heading starts, in order.
    heads: Vec<usize>,
    paragraphs: Vec<Range<usize>>,
}

impl Page {
    pub fn new(text: &str, heads16: &[usize]) -> Self {
        let paragraphs = paragraphs(text).into_iter().map(|(range, _)| tight(text, range)).collect();
        Page { text: text.into(), heads: heads16.iter().map(|at| byte_at(text, *at)).collect(), paragraphs }
    }

    fn paragraph(&self, at: usize) -> Range<usize> {
        let found = self.paragraphs.iter().rev().find(|p| p.start <= at).or(self.paragraphs.first());
        found.cloned().unwrap_or(0..self.text.len())
    }

    fn sentences(&self, paragraph: Range<usize>) -> Vec<Range<usize>> {
        let body = &self.text[paragraph.clone()];
        let mut start = 0;
        sentence_ends(body)
            .into_iter()
            .chain([body.len()])
            .map(|end| {
                let sentence = tight(&self.text, paragraph.start + start..paragraph.start + end);
                start = end;
                sentence
            })
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// The piece of this size around a place.
    pub fn cut(&self, at: usize, size: Size) -> Range<usize> {
        let paragraph = self.paragraph(at);
        match size {
            Size::Word => self.word(at.clamp(paragraph.start, paragraph.end)),
            Size::Sentence => {
                let all = self.sentences(paragraph.clone());
                all.iter().rev().find(|s| s.start <= at).or(all.first()).cloned().unwrap_or(paragraph)
            }
            Size::Paragraph => paragraph,
            Size::Section => {
                let start = self.heads.iter().rev().find(|h| **h <= at).copied().unwrap_or(0);
                let end = self.heads.iter().find(|h| **h > at).copied().unwrap_or(self.text.len());
                tight(&self.text, start..end)
            }
            Size::Page => tight(&self.text, 0..self.text.len()),
        }
    }

    fn word(&self, at: usize) -> Range<usize> {
        let text = &self.text;
        let rest = &text[at..];
        let at = if rest.starts_with(char::is_whitespace) { at + rest.len() - rest.trim_start().len() } else { at };
        let start = text[..at].rfind(char::is_whitespace).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8));
        let end = text[at..].find(char::is_whitespace).map_or(text.len(), |i| at + i);
        let (lead, core, _) = trim(&text[start..end]);
        if core.is_empty() { start..end } else { start + lead.len()..start + lead.len() + core.len() }
    }

    /// The sizes that differ from each other on this page.
    pub fn sizes(&self) -> Vec<Size> {
        let mut out = vec![Size::Word, Size::Sentence];
        if self.paragraphs.len() > 1 || self.paragraphs.first().is_some_and(|p| self.sentences(p.clone()).len() > 1) {
            out.push(Size::Paragraph);
        }
        if !self.heads.is_empty() {
            out.push(Size::Section);
        }
        if self.paragraphs.len() > 1 {
            out.push(Size::Page);
        }
        out
    }
}

fn tight(text: &str, range: Range<usize>) -> Range<usize> {
    let body = &text[range.clone()];
    let start = range.start + body.len() - body.trim_start().len();
    start..(range.start + body.trim_end().len()).max(start)
}

/// Finds a text again in a page that may break its lines elsewhere. The answer
/// gives for every UTF-16 unit of the text its place in the page. When the text
/// is there more than once, the one nearest to `near16` counts.
pub fn find_again(text: &str, page: &str, near16: usize) -> Option<Vec<usize>> {
    let letters = |text: &str| -> String { text.chars().filter(|c| !c.is_whitespace()).collect() };
    let (wanted, all) = (letters(text), letters(page));
    if wanted.is_empty() {
        return None;
    }
    // For every byte of `all`, its UTF-16 place in the page.
    let mut places = Vec::with_capacity(all.len());
    let mut at16 = 0;
    for c in page.chars() {
        if !c.is_whitespace() {
            places.extend(std::iter::repeat_n(at16, c.len_utf8()));
        }
        at16 += c.len_utf16();
    }
    let (start, _) = all.match_indices(&wanted).min_by_key(|(i, _)| places[*i].abs_diff(near16))?;
    let (mut next, mut after) = (start, places[start]);
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        for unit in 0..c.len_utf16() {
            out.push(if c.is_whitespace() { after } else { places[next] + unit });
        }
        if !c.is_whitespace() {
            after = places[next] + c.len_utf16();
            next += c.len_utf8();
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Spring\n\nThe first day. It was “warm”, and Dr. Lee smiled.\n\nThen rain fell.\n\nSummer\n\nHot 🌞 days came.";

    fn page() -> Page {
        let summer = length16(&TEXT[..TEXT.find("Summer").unwrap()]);
        Page::new(TEXT, &[0, summer])
    }

    #[track_caller]
    fn check(at: &str, size: Size, wanted: &str) {
        let page = page();
        assert_eq!(&TEXT[page.cut(TEXT.find(at).unwrap(), size)], wanted);
    }

    #[test]
    fn every_size_is_cut_around_the_word() {
        check("arm”", Size::Word, "warm");
        check("arm”", Size::Sentence, "It was “warm”, and Dr. Lee smiled.");
        check("arm”", Size::Paragraph, "The first day. It was “warm”, and Dr. Lee smiled.");
        check("arm”", Size::Section, "Spring\n\nThe first day. It was “warm”, and Dr. Lee smiled.\n\nThen rain fell.");
        check("arm”", Size::Page, TEXT);
        check("days", Size::Section, "Summer\n\nHot 🌞 days came.");
        check(" It was", Size::Word, "It");
    }

    #[test]
    fn places_outside_the_text_never_break_it() {
        for text in ["", " \n ", "🌞", TEXT] {
            let page = Page::new(text, &[0, 5, 9999]);
            for at in (0..=text.len()).filter(|i| text.is_char_boundary(*i)) {
                for size in [Size::Word, Size::Sentence, Size::Paragraph, Size::Section, Size::Page] {
                    let _ = &text[page.cut(at, size)];
                }
            }
        }
    }

    #[test]
    fn only_sizes_that_differ_are_offered() {
        use Size::*;
        assert_eq!(page().sizes(), [Word, Sentence, Paragraph, Section, Page]);
        assert_eq!(super::Page::new("One sentence to try.", &[]).sizes(), [Word, Sentence]);
        assert_eq!(super::Page::new("One. Two.", &[]).sizes(), [Word, Sentence, Paragraph]);
        assert_eq!(super::Page::new("One.\n\nTwo.", &[]).sizes(), [Word, Sentence, Paragraph, Page]);
    }

    #[test]
    fn a_text_is_found_again_when_only_its_line_breaks_differ() {
        let text = "smiled. Then\nrain";
        let places = find_again(text, TEXT, 0).unwrap();
        let start = |word: &str| length16(&TEXT[..TEXT.find(word).unwrap()]);
        assert_eq!(places[0], start("smiled"));
        assert_eq!(places[8], start("Then"));
        assert_eq!(places[13], start("rain"));
        assert_eq!(places.len(), length16(text));
        assert_eq!(find_again("snow", TEXT, 0), None);
    }

    #[test]
    fn the_nearest_of_two_equal_texts_is_meant() {
        assert_eq!(find_again("ab", "ab cd ab cd ab", 7).unwrap(), [6, 7]);
        assert_eq!(find_again("🌞 x", "a🌞x 🌞\nx", 6).unwrap(), [5, 6, 7, 8]);
    }

    #[test]
    fn a_passage_counts_its_parts_in_the_whole_text() {
        let page = page();
        let passage = Passage { range: page.cut(TEXT.find("days").unwrap(), Size::Paragraph), text: page.text };
        let parts = passage.parts(0);
        assert_eq!(&TEXT[parts[0].range.clone()], "Hot 🌞 days came.");
        assert_eq!(parts[0].start16, length16(&TEXT[..parts[0].range.start]));
    }
}
