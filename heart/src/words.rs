//! How words are said. A small network turns letters into sounds; a list holds
//! only the words it would get wrong, which keeps the whole dictionary near 1 MB.

use crate::math::add_product;

/// The voice's own numbering of sounds.
const SOUNDS: &[(char, u8)] = &[
    (';', 1), (':', 2), (',', 3), ('.', 4), ('!', 5), ('?', 6), ('—', 9), ('…', 10), ('"', 11), ('(', 12), (')', 13),
    (' ', 16), ('A', 24), ('I', 25), ('O', 31), ('Q', 33), ('T', 36), ('W', 39), ('Y', 41), ('ᵊ', 42), ('b', 44),
    ('d', 46), ('f', 48), ('h', 50), ('i', 51), ('j', 52), ('k', 53), ('l', 54), ('m', 55), ('n', 56), ('p', 58),
    ('s', 61), ('t', 62), ('u', 63), ('v', 64), ('w', 65), ('z', 68), ('ɑ', 69), ('ɐ', 70), ('æ', 72), ('ɔ', 76),
    ('ð', 81), ('ʤ', 82), ('ə', 83), ('ɛ', 86), ('ɜ', 87), ('ɡ', 92), ('ɪ', 102), ('ŋ', 112), ('θ', 119), ('ɹ', 123),
    ('ʃ', 131), ('ʧ', 133), ('ʊ', 135), ('ʌ', 138), ('ʒ', 147), ('ˈ', 156), ('ˌ', 157), ('ᵻ', 177),
    // The voice was taught these two in other letters.
    ('ɾ', 36), ('ʔ', 62),
];
pub const STRESS: u8 = 156;
pub const HALF_STRESS: u8 = 157;
const VOWELS: &str = "AIOQWYiuæɑɐɔəɛɜɪʊʌᵻᵊ";

pub fn sounds(text: &str) -> Vec<u8> {
    text.chars().filter_map(|c| SOUNDS.iter().find(|s| s.0 == c).map(|s| s.1)).collect()
}

pub fn spelled(sounds: &[u8]) -> String {
    sounds.iter().filter_map(|n| SOUNDS.iter().find(|s| s.1 == *n).map(|s| s.0)).collect()
}

fn is_one_of(sound: Option<&u8>, set: &str) -> bool {
    sound.is_some_and(|n| SOUNDS.iter().any(|(c, m)| m == n && set.contains(*c)))
}

/// Whether a word starts with a vowel sound, which decides "a/an" and "the".
pub fn opens_with_vowel(said: &[u8]) -> bool {
    is_one_of(said.iter().find(|s| !matches!(**s, STRESS | HALF_STRESS)), VOWELS)
}

/// The ending added to a word, chosen the way English does it.
fn with_ending(mut said: Vec<u8>, ending: &str) -> Vec<u8> {
    let last = said.last().copied();
    let last = last.as_ref();
    let before = said.len().checked_sub(2).map(|i| said[i]);
    let flap = is_one_of(last, "t") && is_one_of(before.as_ref(), "AIOWYiuæɑəɛɪɹʊʌ");
    let add = match ending {
        "s" if is_one_of(last, "ptkfθ") => "s",
        "s" if is_one_of(last, "szʃʒʧʤ") => "ᵻz",
        "s" => "z",
        "ed" if is_one_of(last, "td") => "ᵻd",
        "ed" if is_one_of(last, "pkfθʃsʧ") => "t",
        "ed" => "d",
        "ing" => "ɪŋ",
        "ll" => "ᵊl",
        "d" if is_one_of(last, "td") => "ᵻd",
        "d" => "d",
        "ve" => "əv",
        "re" => "əɹ",
        _ => "",
    };
    if flap && matches!(ending, "ed" | "ing") {
        said.pop();
        said.extend(sounds("ɾ"));
    }
    said.extend(sounds(add));
    said
}

struct Letters {
    around: usize,
    before: usize,
    letter: Vec<f32>,
    sound: Vec<f32>,
    letter_size: usize,
    sound_size: usize,
    layers: [(Vec<f32>, Vec<f32>); 3],
    says: Vec<Vec<u8>>,
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(count)?;
        self.0 = tail;
        Some(head)
    }
    fn short(&mut self) -> Option<usize> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?) as usize)
    }
    fn long(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
    fn floats(&mut self, count: usize) -> Option<Vec<f32>> {
        Some(self.take(count * 4)?.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
    }
    fn grid(&mut self, rows: usize, width: usize) -> Option<Vec<f32>> {
        let scale = self.floats(rows)?;
        let packed = self.take(rows * width)?.chunks_exact(width).zip(scale);
        Some(packed.flat_map(|(row, s)| row.iter().map(move |v| *v as i8 as f32 * s)).collect())
    }
}

/// Weights are stored one output per row; the products here want one input per row.
fn turned(grid: &[f32], width: usize) -> Vec<f32> {
    (0..width).flat_map(|c| grid.iter().skip(c).step_by(width).copied()).collect()
}

fn letter_index(letter: u8) -> usize {
    match letter {
        b'a'..=b'z' => (letter - b'a') as usize + 1,
        b'\'' => 27,
        b'-' => 28,
        _ => 0,
    }
}

impl Letters {
    fn read(bytes: &mut Bytes) -> Option<Self> {
        (bytes.take(4)? == b"LET1").then_some(())?;
        let mut sizes = [0; 7];
        for size in &mut sizes {
            *size = bytes.short()?;
        }
        let [around, before, letter_size, sound_size, wide, narrow, classes] = sizes;
        let mut says = Vec::new();
        for _ in 0..classes {
            let length = bytes.take(1)?[0] as usize;
            says.push(sounds(std::str::from_utf8(bytes.take(length)?).ok()?));
        }
        let input = (2 * around + 1) * letter_size + before * sound_size;
        let letter = bytes.grid(29, letter_size)?;
        let sound = bytes.grid(classes + 1, sound_size)?;
        let a = turned(&bytes.grid(wide, input)?, input);
        let b = turned(&bytes.grid(narrow, wide)?, wide);
        let c = turned(&bytes.grid(classes, narrow)?, narrow);
        let layers = [(a, bytes.floats(wide)?), (b, bytes.floats(narrow)?), (c, bytes.floats(classes)?)];
        Some(Letters { around, before, letter, sound, letter_size, sound_size, layers, says })
    }

    fn say(&self, word: &str) -> Vec<u8> {
        let letters: Vec<usize> = word.bytes().map(letter_index).collect();
        let mut said = vec![0; self.before];
        let mut out = Vec::new();
        for i in 0..letters.len() {
            let mut x = Vec::with_capacity(self.layers[0].0.len() / self.layers[0].1.len());
            for at in i as isize - self.around as isize..=(i + self.around) as isize {
                let n = usize::try_from(at).ok().and_then(|at| letters.get(at)).copied().unwrap_or(0);
                x.extend_from_slice(&self.letter[n * self.letter_size..][..self.letter_size]);
            }
            for n in &said[i..] {
                x.extend_from_slice(&self.sound[n * self.sound_size..][..self.sound_size]);
            }
            for (step, (weight, bias)) in self.layers.iter().enumerate() {
                let mut y = bias.clone();
                add_product(&x, weight, &mut y, 1, x.len(), bias.len());
                if step < 2 {
                    y.iter_mut().for_each(|v| *v = v.max(0.0));
                }
                x = y;
            }
            let best = (0..x.len()).max_by(|a, b| x[*a].total_cmp(&x[*b])).unwrap_or(0);
            said.push(best + 1);
            out.extend_from_slice(&self.says[best]);
        }
        out
    }
}

/// Words in order, in groups of 16; each entry shares letters with the one before.
const GROUP: usize = 16;

pub struct Words {
    letters: Letters,
    known: Vec<u8>,
    starts: Vec<usize>,
    entries: Vec<u8>,
}

fn marks(word: &str, size: usize) -> impl Iterator<Item = usize> {
    let hash = word.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let (a, b) = (hash ^ hash >> 29, (hash >> 17).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    (0..7u64).map(move |i| (a.wrapping_add(i.wrapping_mul(b)) >> 7) as usize % (size * 8))
}

impl Words {
    pub fn new(file: &[u8]) -> Option<Self> {
        let mut bytes = Bytes(file);
        let letters = Letters::read(&mut bytes)?;
        let size = bytes.long()?;
        let known = bytes.take(size)?.to_vec();
        let groups = bytes.long()?;
        let starts = (0..groups).map(|_| bytes.long()).collect::<Option<Vec<usize>>>()?;
        // The last group is there with its first word, so the file is not cut off before it.
        let mut last = Bytes(bytes.0.get(*starts.last()?..)?);
        let length = last.take(2)?[1] as usize;
        last.take(length)?;
        Some(Words { letters, known, starts, entries: bytes.0.to_vec() })
    }

    /// Whether this is a dictionary word (wrongly yes about once in a hundred).
    pub fn knows(&self, word: &str) -> bool {
        !self.known.is_empty() && marks(word, self.known.len()).all(|m| self.known[m / 8] >> (m % 8) & 1 == 1)
    }

    fn find(&self, word: &str) -> Option<Vec<u8>> {
        let first = |start: &usize| {
            let entry = &self.entries[*start..];
            &entry[2..2 + entry[1] as usize]
        };
        let group = self.starts.partition_point(|s| first(s) <= word.as_bytes()).checked_sub(1)?;
        let mut bytes = Bytes(&self.entries[self.starts[group]..]);
        let mut name = Vec::new();
        for _ in 0..GROUP {
            let shared = bytes.take(1)?[0] as usize;
            let length = bytes.take(1)?[0] as usize;
            name.truncate(shared);
            name.extend_from_slice(bytes.take(length)?);
            let length = bytes.take(1)?[0] as usize;
            let said = bytes.take(length)?;
            if name == word.as_bytes() {
                return Some(said.to_vec());
            }
        }
        None
    }

    pub fn say(&self, word: &str) -> Vec<u8> {
        if let Some(said) = self.find(word) {
            return said;
        }
        if let Some((stem, ending)) = word.rsplit_once('\'')
            && !stem.is_empty()
            && matches!(ending, "s" | "" | "d" | "ll" | "ve" | "re")
        {
            return with_ending(self.say(stem), ending);
        }
        self.derived_from_listed(word).unwrap_or_else(|| self.letters.say(word))
    }

    /// Another reading of the same spelling, such as the verb "record".
    pub fn say_as(&self, word: &str, reading: char) -> Option<Vec<u8>> {
        self.find(&format!("{word}#{reading}"))
    }

    /// "Repos" from "repo", when the list has the shorter word.
    fn derived_from_listed(&self, word: &str) -> Option<Vec<u8>> {
        let listed = |stem: &str| (stem.len() > 2).then(|| self.find(stem)).flatten();
        if let Some(stem) = word.strip_suffix("ing") {
            let doubled = || stem.strip_suffix(|c: char| stem[..stem.len() - 1].ends_with(c)).and_then(listed);
            let said = listed(stem).or_else(|| listed(&format!("{stem}e"))).or_else(doubled)?;
            return Some(with_ending(said, "ing"));
        }
        if let Some(stem) = word.strip_suffix("ed") {
            let doubled = || stem.strip_suffix(|c: char| stem[..stem.len() - 1].ends_with(c)).and_then(listed);
            let said = listed(stem).or_else(|| listed(&format!("{stem}e"))).or_else(doubled)?;
            return Some(with_ending(said, "ed"));
        }
        let stem = word.strip_suffix('s').filter(|stem| !stem.ends_with('s'))?;
        let whole = || stem.strip_suffix("ie").and_then(|s| listed(&format!("{s}y")));
        let shorter = || stem.strip_suffix('e').filter(|s| s.ends_with(['s', 'x', 'z', 'h'])).and_then(listed);
        listed(stem).or_else(whole).or_else(shorter).map(|said| with_ending(said, "s"))
    }
}

/// Builds the file `Words::new` reads, from the network and the full dictionary.
/// Shorter words come first so that longer ones can lean on them.
pub fn pack(letters: &[u8], lexicon: &str) -> Option<Vec<u8>> {
    let mut all: Vec<(&str, Vec<u8>)> = lexicon
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(word, _)| word.len() < 64)
        .map(|(word, said)| (word, sounds(&said.replace(' ', ""))))
        .collect();
    all.sort_by_key(|(word, _)| (word.len(), *word));
    let mut known = vec![0u8; all.len() * 10 / 8];
    let size = known.len();
    all.iter().flat_map(|(word, _)| marks(word, size)).for_each(|m| known[m / 8] |= 1 << (m % 8));

    let net = Letters::read(&mut Bytes(letters))?;
    let mut words = Words { letters: net, known: Vec::new(), starts: Vec::new(), entries: Vec::new() };
    let mut listed: Vec<(&str, Vec<u8>)> = Vec::new();
    for same in all.chunk_by(|a, b| a.0.len() == b.0.len()) {
        // Within one length no word can be the start of another.
        (words.starts, words.entries) = arrange(&listed);
        listed.extend(same.iter().filter(|(word, said)| word.contains('#') || words.say(word) != *said).cloned());
        listed.sort_by_key(|(word, _)| *word);
    }
    let (starts, entries) = arrange(&listed);
    let mut out = letters.to_vec();
    out.extend((known.len() as u32).to_le_bytes());
    out.extend(known);
    out.extend((starts.len() as u32).to_le_bytes());
    starts.iter().for_each(|s| out.extend((*s as u32).to_le_bytes()));
    out.extend(entries);
    Some(out)
}

fn arrange(listed: &[(&str, Vec<u8>)]) -> (Vec<usize>, Vec<u8>) {
    let (mut starts, mut entries) = (Vec::new(), Vec::new());
    for group in listed.chunks(GROUP) {
        starts.push(entries.len());
        let mut last = "";
        for (word, said) in group {
            let shared = word.bytes().zip(last.bytes()).take_while(|(a, b)| a == b).count();
            entries.extend([shared as u8, (word.len() - shared) as u8]);
            entries.extend(&word.as_bytes()[shared..]);
            entries.push(said.len() as u8);
            entries.extend(said);
            last = word;
        }
    }
    (starts, entries)
}
