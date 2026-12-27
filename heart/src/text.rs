//! From selected text to pieces the voice can say, keeping track of which
//! letters on screen every sound belongs to.

use crate::numbers::{MONTHS, cardinal, decade, joined, number, ordinal};
use crate::voice::LONGEST;
use crate::words::{HALF_STRESS, STRESS, Words, opens_with_vowel, sounds};
use std::ops::Range;

/// The silence that follows a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gap {
    None,
    /// After a heading or a list item.
    Short,
    Paragraph,
}

/// A stretch of the text short enough to be spoken in one go.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub range: Range<usize>,
    /// Where it starts, counted the way macOS counts text.
    pub start16: usize,
    pub gap: Gap,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    /// The letters, counted the way macOS counts text.
    pub letters: Range<usize>,
    /// Its place in `Piece::sounds`.
    pub sounds: Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub sounds: Vec<u8>,
    pub words: Vec<Word>,
}

/// The first part is short so that sound starts at once.
const FIRST: usize = 100;
const LATER: usize = 200;
const MOST: usize = 300;

pub fn length16(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

fn is_bullet(line: &str) -> bool {
    let line = line.trim_start();
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    line.starts_with(['•', '◦', '▪', '‣', '·'])
        || ["- ", "* ", "+ ", "– "].iter().any(|b| line.starts_with(b))
        || (digits.len() < line.len() && line.len() - digits.len() < 4 && (digits.starts_with(". ") || digits.starts_with(") ")))
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end().trim_end_matches(['"', '”', '’', '\'', ')', ']']).ends_with(['.', '!', '?', '…', ':', ';', ','])
}

/// Paragraphs as ranges of the text, each with the silence after it.
pub fn paragraphs(text: &str) -> Vec<(Range<usize>, Gap)> {
    let mut lines = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive(['\n', '\r', '\u{2028}', '\u{2029}', '\u{0b}', '\u{0c}']) {
        lines.push(at..at + line.len());
        at += line.len();
    }
    // Text from terminals, mail and PDFs breaks lines at a fixed width; those
    // breaks are not paragraphs.
    let size = |r: &Range<usize>| text[r.clone()].trim().chars().count();
    let longest = lines.iter().map(size).max().unwrap_or(0);
    let full: Vec<_> = lines.iter().filter(|r| size(r) * 3 > longest * 2).collect();
    let open = full.iter().filter(|r| !ends_sentence(&text[(**r).clone()])).count();
    let wrapped = (45..=110).contains(&longest) && full.len() > 1 && open * 2 >= full.len();

    let mut out: Vec<(Range<usize>, Gap)> = Vec::new();
    let mut joins = false;
    for (i, line) in lines.iter().enumerate() {
        let content = &text[line.clone()];
        if content.trim().is_empty() {
            joins = false;
            continue;
        }
        let blank_after = lines.get(i + 1).is_none_or(|next| text[next.clone()].trim().is_empty());
        match out.last_mut() {
            Some((last, _)) if joins && !is_bullet(content) => last.end = line.end,
            _ => out.push((line.clone(), Gap::Paragraph)),
        }
        joins = wrapped && !blank_after && size(line) * 3 > longest * 2;
    }
    let last = out.len().saturating_sub(1);
    for (i, (range, gap)) in out.iter_mut().enumerate() {
        let content = text[range.clone()].trim();
        let heading = content.chars().count() <= 80 && !ends_sentence(content);
        if i == last {
            *gap = Gap::None;
        } else if heading || is_bullet(content) {
            *gap = Gap::Short;
        }
    }
    out
}

const TITLES: &[&str] = &[
    "mr", "mrs", "ms", "dr", "st", "prof", "sr", "jr", "vs", "etc", "inc", "ltd", "co", "no", "fig", "eq", "e.g", "i.e",
    "approx", "dept", "est", "vol", "pp", "p", "gen", "sen", "rep", "gov", "jan", "feb", "mar", "apr", "jun", "jul",
    "aug", "sep", "sept", "oct", "nov", "dec", "cf", "al",
];

/// Places inside a paragraph where a sentence ends, as byte offsets.
pub fn sentence_ends(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut rest = text.char_indices().peekable();
    while let Some((i, c)) = rest.next() {
        if !matches!(c, '.' | '!' | '?' | '…') {
            continue;
        }
        let mut end = i + c.len_utf8();
        while let Some((j, next)) = rest.next_if(|(_, n)| matches!(n, '.' | '!' | '?' | '"' | '”' | '’' | '\'' | ')' | ']')) {
            end = j + next.len_utf8();
        }
        if !text[end..].starts_with(char::is_whitespace) {
            continue;
        }
        let word = text[..i].rsplit(|w: char| w.is_whitespace() || w == '(').next().unwrap_or("");
        let initial = word.chars().count() == 1 && word.starts_with(char::is_uppercase) && word != "I";
        let shortened = c == '.' && (initial || TITLES.contains(&word.to_lowercase().as_str()));
        let next = text[end..].trim_start().chars().next();
        if !shortened && next.is_some_and(|n| !n.is_lowercase()) {
            out.push(end);
        }
    }
    out
}

/// Cuts text into parts: whole sentences, gathered up to a comfortable length.
pub fn split(text: &str) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    let (mut seen, mut seen16) = (0, 0);
    for (range, gap) in paragraphs(text) {
        let body = &text[range.clone()];
        let mut ends = sentence_ends(body);
        ends.push(body.len());
        let mut start = 0;
        let mut cuts = Vec::new();
        for (i, end) in ends.iter().enumerate() {
            let limit = if out.is_empty() && cuts.is_empty() { FIRST } else { LATER };
            while end - start > MOST {
                let cut = best_cut(&body[start..*end], limit);
                start += cut;
                cuts.push(start);
            }
            if ends.get(i + 1).is_none_or(|next| next - start > limit) && *end > start {
                start = *end;
                cuts.push(start);
            }
        }
        let mut start = 0;
        for cut in cuts {
            let piece = &body[start..cut];
            let from = range.start + start + (piece.len() - piece.trim_start().len());
            let to = range.start + start + piece.trim_end().len();
            start = cut;
            if from < to {
                seen16 += length16(&text[seen..from]);
                seen = from;
                out.push(Part { range: from..to, start16: seen16, gap: Gap::None });
            }
        }
        if let Some(last) = out.last_mut() {
            last.gap = gap;
        }
    }
    out
}

/// Where to cut a sentence that is too long: after a comma if possible.
fn best_cut(text: &str, near: usize) -> usize {
    let mut soft = None;
    let mut space = None;
    let mut last = ' ';
    for (i, c) in text.char_indices() {
        if c.is_whitespace() && i > near / 3 {
            if i > MOST && (space.is_some() || soft.is_some()) {
                break;
            }
            if matches!(last, ',' | ';' | ':' | '—' | '–' | ')') && (i <= near || soft.is_none()) {
                soft = Some(i);
            }
            if i <= near || space.is_none() {
                space = Some(i);
            }
        }
        if i > MOST && space.is_none() {
            return i;
        }
        last = c;
    }
    soft.or(space).unwrap_or(text.len())
}

/// One thing to say, before its neighbours are known.
#[derive(Clone, Debug, PartialEq)]
enum Say {
    Word(String),
    /// Letters said by name.
    Letters(String),
}

struct Token {
    letters: Range<usize>,
    says: Vec<Say>,
    before: &'static str,
    after: &'static str,
}

/// A user's own reading: "PR" said as "pull request".
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub word: String,
    pub say: String,
}

pub struct Reader<'a> {
    pub words: &'a Words,
    pub own: &'a [Entry],
}

impl Reader<'_> {
    /// The sounds of one part. A part full of long numbers may need several pieces.
    pub fn pieces(&self, text: &str, part: &Part) -> Vec<Piece> {
        let tokens = self.tokens(&text[part.range.clone()], part.start16);
        let ends = part.gap != Gap::None || part.range.end >= text.trim_end().len();
        self.join(&tokens, ends)
    }

    fn tokens(&self, text: &str, start16: usize) -> Vec<Token> {
        let mut raw: Vec<(Range<usize>, String)> = Vec::new();
        let (mut at, mut from, mut word) = (start16, start16, String::new());
        for c in text.chars().chain([' ']) {
            if c.is_whitespace() {
                if !word.is_empty() {
                    // "exam-⏎ple" at the end of a line is one word.
                    if c == '\n' && word.len() > 2 && word.ends_with('-') && !word.ends_with("--") {
                        word.pop();
                        at += 1;
                        continue;
                    }
                    raw.push((from..at, std::mem::take(&mut word)));
                }
                at += c.len_utf16();
                from = at;
                continue;
            }
            fold(c, &mut word);
            at += c.len_utf16();
        }

        let mut out: Vec<Token> = Vec::new();
        let mut i = 0;
        while i < raw.len() {
            let (range, word) = &raw[i];
            let (lead, core, tail) = trim(word);
            let mut letters = range.start + length16(lead)..range.end - length16(tail);
            letters.end = letters.end.max(letters.start + 1).min(range.end);
            let mut token = Token { letters, says: vec![], before: "", after: "" };
            token.before = if lead.contains('(') { "(" } else { "" };
            token.after = pause(tail);
            if let Some((count, says, last)) = self.own_reading(&raw[i..]) {
                token.letters.end = raw[i + count - 1].0.end - length16(last);
                token.after = pause(last);
                token.says = says;
                out.push(token);
                i += count;
                continue;
            }
            let next = raw.get(i + 1).map_or("", |(_, w)| w.as_str());
            let shouting = i > 0 && is_shouting(&raw[i - 1].1) || is_shouting(next);
            token.says = self.expand(core, tail, next, shouting);
            // "5 km": the unit belongs to the number.
            if core.ends_with(|c: char| c.is_ascii_digit()) && tail.is_empty() {
                let (_, unit_core, unit_tail) = trim(next);
                if let Some(unit) = unit(unit_core, core.trim_start_matches(['$', '£', '€']) == "1", true) {
                    out.push(token);
                    let range = &raw[i + 1].0;
                    let letters = range.start..range.end - length16(unit_tail);
                    out.push(Token { letters, says: unit, before: "", after: pause(unit_tail) });
                    i += 2;
                    continue;
                }
            }
            if token.says.is_empty() {
                // A lone mark: a dash is a pause, a bullet is nothing.
                if let Some(last) = out.last_mut().filter(|t| t.after.is_empty()) {
                    last.after = match word.as_str() {
                        "-" | "--" | "—" | "–" => " — ",
                        w => pause(w),
                    };
                }
            } else {
                out.push(token);
            }
            i += 1;
        }
        out
    }

    /// The user's own reading, which may cover several words.
    fn own_reading<'t>(&self, raw: &'t [(Range<usize>, String)]) -> Option<(usize, Vec<Say>, &'t str)> {
        self.own.iter().find_map(|entry| {
            let count = entry.word.split_whitespace().count();
            if count == 0 || count > raw.len() {
                return None;
            }
            let mut tail = "";
            let mut plural = false;
            for (i, (want, (_, have))) in entry.word.split_whitespace().zip(raw).enumerate() {
                let (_, core, after) = trim(have);
                let (core, want) = (core.to_lowercase(), want.to_lowercase());
                let last = i + 1 == count;
                plural = last && core.strip_suffix('s') == Some(&want);
                if core != want && !plural || !last && !after.is_empty() {
                    return None;
                }
                tail = after;
            }
            let said = if plural { format!("{}s", entry.say) } else { entry.say.clone() };
            let says = said.split_whitespace().flat_map(|w| {
                let mut word = String::new();
                w.chars().for_each(|c| fold(c, &mut word));
                let (_, core, after) = trim(&word);
                self.expand(core, after, "", false)
            });
            Some((count, says.collect(), tail))
        })
    }

    /// Everything one written word stands for.
    fn expand(&self, core: &str, tail: &str, next: &str, shouting: bool) -> Vec<Say> {
        let words = |list: &[&str]| list.iter().map(|w| Say::Word(w.to_string())).collect::<Vec<_>>();
        let lower = core.to_lowercase();
        if core.is_empty() {
            return vec![];
        }
        let known = match core {
            "&" => &["and"][..],
            "+" => &["plus"],
            "=" | "==" => &["equals"],
            "%" => &["percent"],
            "@" => &["at"],
            "<" => &["less", "than"],
            ">" => &["greater", "than"],
            "≤" | "<=" => &["at", "most"],
            "≥" | ">=" => &["at", "least"],
            "≠" | "!=" => &["is", "not"],
            "×" => &["times"],
            "→" | "->" | "=>" => &["to"],
            "≈" => &["about"],
            "°" => &["degrees"],
            _ => &[],
        };
        if !known.is_empty() {
            return words(known);
        }
        let dotted = tail.starts_with('.');
        match lower.as_str() {
            "e.g" => return words(&["for", "example"]),
            "i.e" => return words(&["that", "is"]),
            "etc" => return words(&["etc"]),
            "vs" => return words(&["versus"]),
            "w/" => return words(&["with"]),
            "w/o" => return words(&["without"]),
            "no" if dotted && next.starts_with(|c: char| c.is_ascii_digit()) => return words(&["number"]),
            "st" if dotted || core == "St" => {
                return words(&[if next.starts_with(char::is_uppercase) { "saint" } else { "street" }]);
            }
            "approx" => return words(&["approximately"]),
            "fig" if dotted => return words(&["figure"]),
            "dept" => return words(&["department"]),
            "prof" if dotted => return words(&["professor"]),
            "jr" if dotted => return words(&["junior"]),
            "sr" if dotted => return words(&["senior"]),
            "inc" if dotted => return words(&["incorporated"]),
            "ltd" if dotted => return words(&["limited"]),
            _ => {}
        }
        let dates = dotted || next.starts_with(|c: char| c.is_ascii_digit());
        if dates && matches!(lower.len(), 3 | 4) && core.starts_with(char::is_uppercase) && !matches!(lower.as_str(), "may" | "mar") {
            let short = if lower == "sept" { "sep" } else { &lower };
            if let Some(month) = MONTHS.iter().find(|m| m.starts_with(short) && short.len() == 3) {
                return words(&[month]);
            }
        }
        if let Some(address) = web_address(core) {
            return self.scan(&address, false);
        }
        // Keys, hashes and codes are not for reading aloud letter by letter.
        if core.len() > 40 && !core.contains(['-', '/', '_', '.']) {
            return words(&["a", "long", "code"]);
        }
        self.scan(core, shouting)
    }

    fn scan(&self, core: &str, shouting: bool) -> Vec<Say> {
        let mut out = Vec::new();
        if core.contains('-') && !core.contains(|c: char| c.is_ascii_digit()) && self.words.knows(&core.to_lowercase()) {
            return vec![Say::Word(core.to_lowercase())];
        }
        // Initials: "U.S", "a.m", "J.R.R".
        let initials = core.split('.').all(|p| p.len() == 1 && p.as_bytes()[0].is_ascii_alphabetic());
        if core.contains('.') && initials {
            return vec![Say::Letters(core.replace('.', "").to_lowercase())];
        }
        let path = core.matches('/').count() > 1 || core.contains('/') && core.contains('.') || core.starts_with(['/', '~']);
        let mut rest = core;
        let mut money = None;
        while let Some(c) = rest.chars().next() {
            let before = core[..core.len() - rest.len()].chars().next_back();
            let after = rest[c.len_utf8()..].chars().next();
            if c.is_ascii_digit() || (c == '.' && after.is_some_and(|a| a.is_ascii_digit()) && before.is_none_or(|b| !b.is_ascii_alphanumeric())) {
                rest = self.scan_number(rest, before, money.take(), &mut out);
                continue;
            }
            if c.is_ascii_alphabetic() || c == '\'' {
                let end = rest.find(|c: char| !c.is_ascii_alphabetic() && c != '\'').unwrap_or(rest.len());
                self.letters(&rest[..end], rest[end..].chars().next(), shouting, &mut out);
                rest = &rest[end..];
                continue;
            }
            rest = &rest[c.len_utf8()..];
            let digit_next = after.is_some_and(|a| a.is_ascii_digit());
            let said = match c {
                '$' => { money = Some("dollar"); "" }
                '€' => { money = Some("euro"); "" }
                '£' => { money = Some("pound"); "" }
                '¥' => { money = Some("yen"); "" }
                '₹' => { money = Some("rupee"); "" }
                '-' | '−' if before.is_none() && digit_next => "minus",
                '~' | '≈' if digit_next => "about",
                '#' if digit_next => "number",
                '+' if digit_next || after.is_none() && before.is_some() => "plus",
                '&' => "and",
                '%' => "percent",
                '@' => "at",
                '=' => "equals",
                '×' => "times",
                '→' => "to",
                '°' => match after { Some('C') => "celsius", Some('F') => "fahrenheit", _ => "" },
                '.' if before.is_some() && after.is_some_and(|a| a.is_ascii_alphanumeric()) => {
                    // "end.Next" is a missing space, "index.html" is a name.
                    let sentence = before.is_some_and(|b| b.is_ascii_lowercase()) && after.is_some_and(|a| a.is_ascii_uppercase());
                    if sentence { "" } else { "dot" }
                }
                '/' if path && after.is_some() => "slash",
                '/' if before.is_some_and(|b| b.is_ascii_alphabetic()) && after.is_some() => "or",
                _ => "",
            };
            if c == '°' {
                out.push(Say::Word("degrees".into()));
                if !said.is_empty() {
                    rest = &rest[1..];
                }
            }
            if !said.is_empty() {
                out.push(Say::Word(said.into()));
            }
        }
        out
    }

    /// A number at the start of `text` with whatever is attached to it.
    fn scan_number<'t>(&self, text: &'t str, before: Option<char>, money: Option<&str>, out: &mut Vec<Say>) -> &'t str {
        let mut say = |list: Vec<String>| out.extend(list.into_iter().map(Say::Word));
        let end = text.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',' | ':' | '/' | '-' | '–' | '—' | '×' | 'x')).unwrap_or(text.len());
        let whole = text[..end].trim_end_matches(|c: char| !c.is_ascii_digit());
        if money.is_none()
            && !before.is_some_and(|b| b.is_ascii_alphabetic())
            && let Some(list) = joined(whole)
        {
            say(list);
            return &text[whole.len()..];
        }
        let end = whole.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',')).unwrap_or(whole.len());
        let digits = whole[..end].trim_end_matches(['.', ',']);
        let rest = &text[digits.len()..];
        let end = rest.find(|c: char| !c.is_ascii_alphabetic() && !matches!(c, '/' | '°' | 'µ' | 'μ')).unwrap_or(rest.len());
        let suffix = &rest[..end];
        let one = digits == "1";
        if matches!(suffix.to_lowercase().as_str(), "st" | "nd" | "rd" | "th")
            && let Ok(n) = digits.replace(',', "").parse()
        {
            say(ordinal(n));
            return &rest[suffix.len()..];
        }
        if suffix == "s" && digits.ends_with('0') && matches!(digits.len(), 2 | 4) {
            say(decade(digits));
            return &rest[1..];
        }
        let scale = match suffix {
            "K" | "k" => Some("thousand"),
            "M" if money.is_some() || !digits.contains('.') || digits.len() < 5 => Some("million"),
            "B" | "bn" => Some("billion"),
            "T" if money.is_some() => Some("trillion"),
            _ => None,
        };
        if let Some(coin) = money {
            let (main, cents) = digits.split_once('.').unwrap_or((digits, ""));
            let coins = |n: &str, coin: &str| if n == "1" || coin == "yen" { coin.to_string() } else { format!("{coin}s") };
            if let Some(scale) = scale {
                say(number(digits));
                say(vec![scale.into(), coins("2", coin)]);
                return &rest[suffix.len()..];
            }
            say(number(main));
            say(vec![coins(main, coin)]);
            if cents.len() == 2 && cents != "00" {
                say([vec!["and".into()], cardinal(cents.parse().unwrap_or(0))].concat());
                if coin == "dollar" || coin == "euro" {
                    say(vec![coins(cents.trim_start_matches('0'), "cent")]);
                }
            }
            return rest;
        }
        say(number(digits));
        if let Some(scale) = scale {
            say(vec![scale.into()]);
            return &rest[suffix.len()..];
        }
        if let Some(unit) = unit(suffix, one, false) {
            out.extend(unit);
            return &rest[suffix.len()..];
        }
        rest
    }

    /// A run of letters: a word, a name in capitals, or several words run together.
    fn letters(&self, run: &str, after: Option<char>, shouting: bool, out: &mut Vec<Say>) {
        let run = run.trim_matches('\'');
        if run.is_empty() {
            return;
        }
        let lower = run.to_lowercase();
        if run.len() == 1 {
            // "v2" is a version; other single letters are said by name.
            let version = lower == "v" && after.is_some_and(|a| a.is_ascii_digit());
            let word = matches!(run, "a" | "I" | "A") && after.is_none();
            out.push(match () {
                _ if version => Say::Word("version".into()),
                _ if word => Say::Word(run.into()),
                _ => Say::Letters(lower),
            });
            return;
        }
        let capitals = run.bytes().filter(u8::is_ascii_uppercase).count();
        let known = self.words.knows(&lower);
        let (stem, plural) = match run.strip_suffix("'s").or_else(|| run.strip_suffix("'S").filter(|_| !known)).or_else(|| run.strip_suffix('s')) {
            Some(stem) if stem.len() > 1 && stem.bytes().all(|b| b.is_ascii_uppercase()) => (stem, "s"),
            _ => (run, ""),
        };
        if stem.bytes().all(|b| b.is_ascii_uppercase()) {
            const PLAIN: &[&str] = &[
                "am", "an", "as", "at", "be", "by", "do", "go", "he", "if", "in", "is", "me", "my", "no", "of", "ok", "on",
                "or", "so", "to", "up", "us", "we", "hi", "oh",
            ];
            let stem_lower = stem.to_lowercase();
            let word = match stem.len() {
                2 if shouting => PLAIN.contains(&stem_lower.as_str()) || stem == "IT",
                2 => PLAIN.contains(&stem_lower.as_str()) && !matches!(stem, "US" | "AM"),
                3..=5 => self.words.knows(&stem_lower) || known,
                _ => has_vowel(&stem_lower),
            };
            if word {
                out.push(Say::Word(lower));
            } else {
                out.push(Say::Letters(stem_lower + plural.replace('s', "+").as_str()));
            }
            return;
        }
        if known || capitals == 0 || capitals == 1 && run.as_bytes()[0].is_ascii_uppercase() {
            let base = lower.split('\'').next().unwrap_or(&lower);
            if !known && base.len() <= 5 && !has_vowel(base) {
                out.push(Say::Letters(base.into()));
            } else {
                out.push(Say::Word(lower));
            }
            return;
        }
        // "InfoTransfer", "HTTPServer".
        let bytes = run.as_bytes();
        let mut start = 0;
        for i in 1..=bytes.len() {
            let cut = i == bytes.len()
                || bytes[i].is_ascii_uppercase()
                    && (bytes[i - 1].is_ascii_lowercase() || bytes.get(i + 1).is_some_and(u8::is_ascii_lowercase));
            if cut && i > start {
                // Without a seam, as in "O'BRIEN", it is one word.
                if i - start == bytes.len() {
                    return out.push(Say::Word(lower));
                }
                self.letters(&run[start..i], (i < bytes.len()).then_some('-'), shouting, out);
                start = i;
            }
        }
    }

    /// Chooses readings that depend on the neighbours and writes the sounds out.
    fn join(&self, tokens: &[Token], ends: bool) -> Vec<Piece> {
        let flat: Vec<(usize, &Say)> = tokens.iter().enumerate().flat_map(|(t, k)| k.says.iter().map(move |s| (t, s))).collect();
        let mut said: Vec<Vec<u8>> = vec![Vec::new(); flat.len()];
        for i in (0..flat.len()).rev() {
            let (token, say) = flat[i];
            let last = flat.get(i + 1).is_none_or(|(next, _)| *next != token);
            let stop = last && !tokens[token].after.is_empty() || i + 1 == flat.len();
            let word = |j: Option<usize>| match j.and_then(|j| flat.get(j)) {
                Some((_, Say::Word(w))) => w.as_str(),
                _ => "",
            };
            let around = Around {
                before: word(i.checked_sub(1)),
                earlier: word(i.checked_sub(2)),
                after: word(Some(i + 1)),
                stop,
                vowel_next: said.get(i + 1).is_some_and(|s| opens_with_vowel(s)),
                opens: i == 0 || i.checked_sub(1).is_some_and(|j| matches!(tokens[flat[j].0].after, "." | "!" | "?")),
            };
            said[i] = match say {
                Say::Word(word) => Some(self.word(word, &around)).filter(|said| !said.is_empty()).unwrap_or_else(|| spell(word)),
                Say::Letters(letters) => spell(letters),
            };
        }

        let mut out = vec![Piece::default()];
        let mut said = said.into_iter();
        for token in tokens {
            let sounds_of: Vec<Vec<u8>> = said.by_ref().take(token.says.len()).filter(|s| !s.is_empty()).collect();
            let size: usize = sounds_of.iter().map(|s| s.len() + 1).sum::<usize>() + 4;
            if out.last().is_some_and(|p| p.sounds.len() + size > LONGEST - 2) {
                out.push(Piece::default());
            }
            let Some(piece) = out.last_mut() else { continue };
            if !piece.sounds.is_empty() && !piece.sounds.ends_with(&sounds(" ")) {
                piece.sounds.extend(sounds(" "));
            }
            piece.sounds.extend(sounds(token.before));
            let start = piece.sounds.len();
            piece.sounds.extend(sounds_of.join(&sounds(" ")[0]));
            piece.sounds.truncate(LONGEST - 4);
            if piece.sounds.len() > start {
                piece.words.push(Word { letters: token.letters.clone(), sounds: start..piece.sounds.len() });
            }
            piece.sounds.extend(sounds(token.after));
        }
        out.retain(|p| !p.words.is_empty());
        if let Some(piece) = out.last_mut().filter(|_| ends) {
            // A heading without a full stop still ends like a sentence.
            let last = piece.sounds.last().copied();
            if !sounds(".!?…").iter().any(|s| Some(*s) == last) && piece.sounds.len() < LONGEST {
                piece.sounds.extend(sounds("."));
            }
        }
        out
    }

    fn word(&self, word: &str, around: &Around) -> Vec<u8> {
        const ASKS_NOUN: &[&str] = &[
            "a", "an", "the", "this", "that", "my", "your", "his", "her", "its", "our", "their", "any", "each", "every", "no",
            "some", "one", "of", "in", "for", "new", "first", "last", "next", "world",
        ];
        const ASKS_VERB: &[&str] = &[
            "to", "i", "you", "we", "they", "who", "will", "would", "can", "could", "should", "must", "may", "might", "not",
            "don't", "doesn't", "didn't", "can't", "won't", "let's", "please", "i'll", "you'll", "we'll", "they'll",
        ];
        const HAS: &[&str] = &[
            "have", "has", "had", "was", "were", "been", "be", "is", "are", "i've", "you've", "we've", "they've", "having",
        ];
        const SHORT: &[(&str, &str)] = &[
            ("I", "ˌI"), ("an", "ɐn"), ("am", "ɐm"), ("in", "ɪn"), ("and", "ænd"), ("o'clock", "əklˈɑk"), ("is", "ɪz"),
        ];
        let before = around.before.to_lowercase();
        let asks = |list: &[&str]| list.contains(&before.as_str());
        match word {
            "A" if !around.opens => return sounds("ˈA"),
            "a" | "A" => return sounds("ɐ"),
            "the" => return sounds(if around.vowel_next { "ði" } else { "ðə" }),
            "to" if !around.stop => return sounds(if around.vowel_next { "tʊ" } else { "tə" }),
            "in" if around.stop => return sounds("ˈɪn"),
            "used" if around.after == "to" => return sounds("jˈust"),
            "close" if !asks(ASKS_VERB) => return sounds("klˈOs"),
            _ => {}
        }
        if let Some((_, said)) = SHORT.iter().find(|(w, _)| *w == word) {
            return sounds(said);
        }
        let lower = word.to_lowercase();
        let earlier = around.earlier.to_lowercase();
        let past = asks(HAS) || HAS.contains(&earlier.as_str()) && !asks(ASKS_VERB) && !asks(ASKS_NOUN);
        let other = match () {
            _ if past => self.words.say_as(&lower, 'p'),
            _ if asks(ASKS_VERB) => self.words.say_as(&lower, 'v'),
            _ if asks(ASKS_NOUN) => self.words.say_as(&lower, 'n'),
            _ => None,
        };
        other.unwrap_or_else(|| self.words.say(&lower))
    }
}

struct Around<'a> {
    before: &'a str,
    earlier: &'a str,
    after: &'a str,
    /// A pause follows.
    stop: bool,
    vowel_next: bool,
    /// Starts a sentence.
    opens: bool,
}

fn has_vowel(word: &str) -> bool {
    word.contains(['a', 'e', 'i', 'o', 'u', 'y'])
}

fn is_shouting(word: &str) -> bool {
    word.len() > 3 && word.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_punctuation()) && has_vowel(&word.to_lowercase())
}

/// Names of letters, the last one stressed; "+" makes a plural.
fn spell(letters: &str) -> Vec<u8> {
    const NAMES: [&str; 26] = [
        "ˈA", "bˈi", "sˈi", "dˈi", "ˈi", "ˈɛf", "ʤˈi", "ˈAʧ", "ˈI", "ʤˈA", "kˈA", "ˈɛl", "ˈɛm", "ˈɛn", "ˈO", "pˈi", "kjˈu",
        "ˈɑɹ", "ˈɛs", "tˈi", "jˈu", "vˈi", "dˈʌbᵊlju", "ˈɛks", "wˈI", "zˈi",
    ];
    let mut out: Vec<u8> = Vec::new();
    let names = letters.trim_end_matches('+');
    for (i, letter) in names.bytes().filter(u8::is_ascii_lowercase).enumerate() {
        if i > 0 {
            out.iter_mut().filter(|s| **s == STRESS).for_each(|s| *s = HALF_STRESS);
        }
        out.extend(sounds(NAMES[(letter - b'a') as usize]));
    }
    if letters.ends_with('+') {
        out.extend(sounds(if names.ends_with(['s', 'x', 'h']) { "ᵻz" } else { "z" }));
    }
    out
}

fn unit(text: &str, one: bool, spaced: bool) -> Option<Vec<Say>> {
    if let Some((amount, time)) = text.split_once('/').filter(|(a, _)| !a.is_empty()) {
        let mut out = unit(amount, one, false)?;
        out.push(Say::Word("per".into()));
        out.extend(unit(time, true, false)?);
        return Some(out);
    }
    let name = match text {
        "kg" => "kilogram", "g" => "gram", "mg" => "milligram", "km" => "kilometer", "m" => "meter", "cm" => "centimeter",
        "mm" => "millimeter", "nm" => "nanometer", "mi" => "mile", "ft" => "foot", "lb" | "lbs" => "pound", "oz" => "ounce",
        "s" | "sec" | "secs" => "second", "ms" => "millisecond", "ns" => "nanosecond", "µs" | "μs" | "us" => "microsecond",
        "min" | "mins" => "minute", "h" | "hr" | "hrs" => "hour", "KB" | "kB" => "kilobyte", "MB" => "megabyte",
        "GB" => "gigabyte", "TB" => "terabyte", "PB" => "petabyte", "Kb" | "kb" => "kilobit", "Mb" => "megabit",
        "Gb" => "gigabit", "bps" => "bits per second", "kbps" => "kilobits per second", "Mbps" => "megabits per second",
        "Gbps" => "gigabits per second", "Hz" => "hertz", "kHz" => "kilohertz", "MHz" => "megahertz", "GHz" => "gigahertz",
        "W" => "watt", "kW" => "kilowatt", "MW" => "megawatt", "kWh" => "kilowatt hour", "V" => "volt", "mAh" => "milliamp hour",
        "px" => "pixel", "pt" => "point", "fps" => "frames per second", "mph" => "miles per hour", "dB" => "decibel",
        "L" => "liter", "ml" | "mL" => "milliliter", "in" if !spaced => "inch", "yr" | "yrs" => "year",
        "°C" => "degrees celsius", "°F" => "degrees fahrenheit", "ha" if spaced => "hectare",
        _ => return None,
    };
    let many = match name {
        "foot" => "feet".to_string(),
        "inch" => "inches".to_string(),
        n if n.contains(" per ") || n.starts_with("degrees") || n.ends_with("hertz") => n.to_string(),
        n => format!("{n}s"),
    };
    let name = if one { name } else { &many };
    Some(name.split(' ').map(|w| Say::Word(w.into())).collect())
}

/// The part of a web address worth hearing, or an email address as is.
fn web_address(core: &str) -> Option<String> {
    let bare = core.strip_prefix("https://").or_else(|| core.strip_prefix("http://"));
    if bare.is_none() && !core.starts_with("www.") {
        return None;
    }
    let host = bare.unwrap_or(core).split(['/', '?', '#']).next()?;
    Some(host.strip_prefix("www.").unwrap_or(host).to_string())
}

/// Splits marks off both ends of a written word.
pub fn trim(word: &str) -> (&str, &str, &str) {
    // Footnotes stuck to a word, as in "city.[12]".
    let mut body = word;
    while let Some(start) = body.strip_suffix(']').and_then(|b| b.rfind('[')) {
        let inside = &body[start + 1..body.len() - 1];
        if start == 0 || inside.is_empty() || !inside.bytes().all(|b| b.is_ascii_digit()) {
            break;
        }
        body = &body[..start];
    }
    let opens = |c: char| matches!(c, '(' | '[' | '{' | '"' | '“' | '‘' | '\'' | '*' | '_' | '`' | '«' | '|' | '•' | '¿' | '¡' | '…');
    let closes = |c: char| {
        matches!(c, ')' | ']' | '}' | '"' | '”' | '’' | '\'' | '*' | '_' | '`' | '»' | '|' | '.' | ',' | ';' | ':' | '!' | '?' | '…' | '—' | '–')
    };
    let core = body.trim_start_matches(opens);
    let lead = &body[..body.len() - core.len()];
    let short = core.trim_end_matches(closes);
    (lead, short, &word[lead.len() + short.len()..])
}

/// The pause written after a word.
fn pause(tail: &str) -> &'static str {
    for c in tail.chars() {
        return match c {
            '.' if tail.starts_with("...") => "…",
            '.' => ".",
            ',' => ",",
            ';' => ";",
            ':' => ":",
            '!' => "!",
            '?' => "?",
            '…' => "…",
            '—' | '–' => " — ",
            ')' if tail.len() == 1 => ")",
            _ => continue,
        };
    }
    ""
}

/// Plain letters for accented ones, straight quotes for curly ones.
fn fold(c: char, out: &mut String) {
    let plain = match c {
        '\0'..='~' => return out.push(c),
        '’' | '‘' | 'ʼ' | '′' => "'",
        'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
        'À'..='Å' | 'Ā' => "A",
        'ç' | 'ć' | 'č' => "c",
        'Ç' | 'Č' => "C",
        'è'..='ë' | 'ē' | 'ę' | 'ě' => "e",
        'È'..='Ë' | 'Ē' => "E",
        'ì'..='ï' | 'ī' | 'ı' => "i",
        'Ì'..='Ï' | 'İ' => "I",
        'ñ' | 'ń' | 'ň' => "n",
        'Ñ' => "N",
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => "o",
        'Ò'..='Ö' | 'Ø' | 'Ō' => "O",
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => "u",
        'Ù'..='Ü' | 'Ū' => "U",
        'ý' | 'ÿ' => "y",
        'š' | 'ś' | 'ş' => "s",
        'Š' | 'Ş' => "S",
        'ž' | 'ź' | 'ż' => "z",
        'Ž' => "Z",
        'ł' => "l",
        'Ł' => "L",
        'ř' => "r",
        'ğ' => "g",
        'ß' => "ss",
        'æ' => "ae",
        'œ' => "oe",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        'ﬀ' => "ff",
        'ﬃ' => "ffi",
        '‐' | '‑' => "-",
        '⁄' => "/",
        '\u{300}'..='\u{36f}' | '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{fffc}' => "",
        _ => return out.push(c),
    };
    out.push_str(plain);
}

#[cfg(test)]
impl Reader<'_> {
    /// What is said, as words, without how each one sounds.
    pub fn said(&self, text: &str) -> String {
        let says = split(text).into_iter().flat_map(|part| self.tokens(&text[part.range], part.start16)).flat_map(|token| token.says);
        says.map(|say| match say {
            Say::Word(word) => word,
            Say::Letters(letters) => letters.to_uppercase(),
        })
        .collect::<Vec<_>>()
        .join(" ")
    }
}
