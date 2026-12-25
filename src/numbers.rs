//! Numbers, money, times and dates as spoken American English.

const SMALL: [&str; 20] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
];
const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
const LARGE: [(u64, &str); 4] =
    [(1_000_000_000_000, "trillion"), (1_000_000_000, "billion"), (1_000_000, "million"), (1000, "thousand")];
pub const MONTHS: [&str; 12] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november",
    "december",
];

pub fn cardinal(mut n: u64) -> Vec<String> {
    if n < 20 {
        return vec![SMALL[n as usize].into()];
    }
    let mut out = Vec::new();
    for (size, name) in LARGE {
        if n >= size {
            out.extend(cardinal(n / size));
            out.push(name.into());
            n %= size;
        }
    }
    if n >= 100 {
        out.extend([SMALL[(n / 100) as usize].into(), "hundred".into()]);
        n %= 100;
    }
    if n >= 20 {
        out.push(TENS[(n / 10) as usize].into());
        n %= 10;
        if n == 0 {
            return out;
        }
    }
    if n > 0 {
        out.push(SMALL[n as usize].into());
    }
    out
}

pub fn ordinal(n: u64) -> Vec<String> {
    let mut out = cardinal(n);
    let last = out.pop().unwrap_or_default();
    out.push(match last.as_str() {
        "one" => "first".into(),
        "two" => "second".into(),
        "three" => "third".into(),
        "five" => "fifth".into(),
        "eight" => "eighth".into(),
        "nine" => "ninth".into(),
        "twelve" => "twelfth".into(),
        w if w.ends_with('y') => format!("{}ieth", &w[..w.len() - 1]),
        w => format!("{w}th"),
    });
    out
}

pub fn digits(text: &str) -> Vec<String> {
    text.bytes().filter(u8::is_ascii_digit).map(|d| SMALL[(d - b'0') as usize].into()).collect()
}

/// "1999" as "nineteen ninety nine".
fn year(n: u64) -> Vec<String> {
    let (first, last) = (n / 100, n % 100);
    if last == 0 && first % 10 != 0 {
        return [cardinal(first), vec!["hundred".into()]].concat();
    }
    if first.is_multiple_of(10) && last < 10 {
        return cardinal(n);
    }
    let middle = if last < 10 { vec!["oh".into()] } else { vec![] };
    [cardinal(first), middle, cardinal(last)].concat()
}

/// A plain number: "1,200", "3.50", "007", "1999".
pub fn number(text: &str) -> Vec<String> {
    let (whole, part) = text.split_once('.').map_or((text, None), |(a, b)| (a, Some(b)));
    let bare = whole.replace(',', "");
    let mut out = if bare.is_empty() {
        vec![]
    } else if bare.len() > 15 || (bare.len() > 1 && bare.starts_with('0')) {
        digits(&bare)
    } else {
        match bare.parse() {
            Ok(n @ 1010..=2099) if part.is_none() && !whole.contains(',') => year(n),
            Ok(n) => cardinal(n),
            Err(_) => digits(&bare),
        }
    };
    if let Some(part) = part {
        out.push("point".into());
        // Versions such as 1.2.3 keep every point.
        for (i, section) in part.split('.').enumerate() {
            if i > 0 {
                out.push("point".into());
            }
            out.extend(if part.contains('.') && section.len() < 3 { number(section) } else { digits(section) });
        }
    }
    out
}

/// "1980s" and "90s".
pub fn decade(text: &str) -> Vec<String> {
    let mut out = number(text);
    if let Some(last) = out.pop() {
        out.push(match last.strip_suffix('y') {
            Some(stem) => format!("{stem}ies"),
            None if last.ends_with('x') => format!("{last}es"),
            None => format!("{last}s"),
        });
    }
    out
}

fn small(text: &str) -> Option<u64> {
    (1..=4).contains(&text.len()).then(|| text.parse().ok()).flatten()
}

/// Times, dates, fractions, ranges and phone numbers: digits joined by marks.
pub fn joined(text: &str) -> Option<Vec<String>> {
    let mark = text.chars().find(|c| !c.is_ascii_digit() && !matches!(c, '.' | ','))?;
    let parts: Vec<&str> = text.split(mark).collect();
    if parts.iter().any(|p| !p.starts_with(|c: char| c.is_ascii_digit())) {
        return None;
    }
    let one = |n: u64| cardinal(n);
    match (mark, parts.as_slice()) {
        (':', [hour, minute]) if minute.len() == 2 => {
            let (hour, minute) = (small(hour)?, small(minute)?);
            let rest = match minute {
                0 => vec!["o'clock".into()],
                1..10 => [vec!["oh".into()], one(minute)].concat(),
                _ => one(minute),
            };
            Some([one(hour), rest].concat())
        }
        (':', _) => Some(parts.iter().flat_map(|p| number(p)).collect()),
        ('-' | '/', [y, m, d]) if y.len() == 4 => date(small(y)?, small(m)?, small(d)?),
        ('/', [m, d, y]) if y.len() == 4 => date(small(y)?, small(m)?, small(d)?),
        ('/', ["24", "7"]) => Some(["twenty", "four", "seven"].map(String::from).to_vec()),
        ('/', [a, b]) => {
            let (a, b) = (small(a)?, small(b)?);
            let name = match b {
                2 => "half".into(),
                4 => "quarter".into(),
                3 | 5 | 8 | 10 => ordinal(b).concat(),
                _ => String::new(),
            };
            if a == 0 || a >= b || name.is_empty() {
                return Some([one(a), vec!["slash".into()], one(b)].concat());
            }
            let name = match (a, b) {
                (1, _) => name,
                (_, 2) => "halves".into(),
                _ => format!("{name}s"),
            };
            Some([one(a), vec![name]].concat())
        }
        ('-', [first, .., last]) if first.len() == 3 && last.len() == 4 => {
            Some(parts.iter().flat_map(|p| digits(p)).collect())
        }
        ('-' | '–' | '—', [a, b]) => Some([number(a), vec!["to".into()], number(b)].concat()),
        ('x' | '×', _) => Some(parts.iter().map(|p| number(p)).collect::<Vec<_>>().join(&"by".to_string())),
        _ => None,
    }
}

fn date(y: u64, m: u64, d: u64) -> Option<Vec<String>> {
    let month = MONTHS.get((m as usize).checked_sub(1)?)?;
    (1..=31).contains(&d).then(|| [vec![month.to_string()], ordinal(d), number(&y.to_string())].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_said_the_american_way() {
        for (text, said) in [
            ("0", "zero"),
            ("21", "twenty one"),
            ("100", "one hundred"),
            ("1,250,000", "one million two hundred fifty thousand"),
            ("3.5", "three point five"),
            ("1.2.10", "one point two point ten"),
            ("007", "zero zero seven"),
            ("1999", "nineteen ninety nine"),
            ("2000", "two thousand"),
            ("2005", "two thousand five"),
            ("1905", "nineteen oh five"),
            ("1900", "nineteen hundred"),
            ("2025", "twenty twenty five"),
        ] {
            assert_eq!(number(text).join(" "), said, "{text}");
        }
        assert_eq!(ordinal(20).join(" "), "twentieth");
        assert_eq!(ordinal(33).join(" "), "thirty third");
        assert_eq!(decade("1980").join(" "), "nineteen eighties");
    }

    #[test]
    fn joined_numbers_are_understood() {
        for (text, said) in [
            ("3:45", "three forty five"),
            ("9:05", "nine oh five"),
            ("2025-12-25", "december twenty fifth twenty twenty five"),
            ("12/25/2025", "december twenty fifth twenty twenty five"),
            ("1/2", "one half"),
            ("3/4", "three quarters"),
            ("24/7", "twenty four seven"),
            ("10-20", "ten to twenty"),
            ("555-0199", "five five five zero one nine nine"),
            ("415-555-0199", "four one five five five five zero one nine nine"),
            ("1920x1080", "nineteen twenty by ten eighty"),
        ] {
            assert_eq!(joined(text).unwrap_or_default().join(" "), said, "{text}");
        }
        assert_eq!(joined("99:"), None);
    }
}
