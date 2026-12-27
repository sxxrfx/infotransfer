//! What has to be true of the voice, from written words to sound. Texts made by chance come from a seed that is
//! printed when one fails; `SEED=17` runs only that one.

use crate::math::{Rows, Spectrum, add_product};
use crate::numbers::joined;
use crate::sound::{Breath, Tone, audible, fade_edges};
use crate::speaker::{Heart, Speaker, Spoken, Way};
use crate::text::{Entry, Gap, Piece, Reader, length16, split};
use crate::voice::{LONGEST, RATE, STEP, Voice};
use crate::words::{Words, spelled};
use std::f32::consts::TAU;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::LazyLock;

const VOICE: &[u8] = include_bytes!("../../data/voice.bin");
const WORDS: &[u8] = include_bytes!("../../data/words.bin");
static KNOWN: LazyLock<Words> = LazyLock::new(|| Words::new(WORDS).expect("the dictionary opens"));

/// Chance that comes out the same for the same seed.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        (x ^ x >> 31) as usize >> 1
    }

    fn below(&mut self, end: usize) -> usize {
        self.next() % end
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }

    fn level(&mut self) -> f32 {
        self.below(2001) as f32 / 1000.0 - 1.0
    }
}

fn many(count: u64, test: impl Fn(&mut Dice)) {
    let only = std::env::var("SEED").ok().map(|seed| seed.parse().expect("SEED is a number"));
    for seed in only.map_or(0..count, |seed: u64| seed..seed + 1) {
        if let Err(problem) = catch_unwind(AssertUnwindSafe(|| test(&mut Dice(seed)))) {
            eprintln!("run it again with SEED={seed}");
            resume_unwind(problem);
        }
    }
}

fn entry(word: &str, say: &str) -> Entry {
    Entry { word: word.into(), say: say.into() }
}

fn pieces(text: &str) -> Vec<Piece> {
    let reader = Reader { words: &KNOWN, own: &[] };
    split(text).iter().flat_map(|part| reader.pieces(text, part)).collect()
}

fn phonemes(text: &str) -> String {
    pieces(text).iter().map(|piece| spelled(&piece.sounds)).collect::<Vec<_>>().join("|")
}

fn letters(text: &str) -> Vec<String> {
    let units: Vec<u16> = text.encode_utf16().collect();
    pieces(text).into_iter().flat_map(|piece| piece.words).map(|word| String::from_utf16(&units[word.letters]).expect("whole letters")).collect()
}

fn say(text: &str, way: &Way) -> Vec<Spoken> {
    let mut heart = Heart::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../data").into());
    split(text).iter().flat_map(|part| heart.say(text, part, way).expect("it speaks")).collect()
}

fn length(spoken: &[Spoken]) -> f32 {
    spoken.iter().map(|one| one.samples.len()).sum::<usize>() as f32 / RATE as f32
}

fn loudness(samples: &[f32]) -> f32 {
    10.0 * (samples.iter().map(|v| v * v).sum::<f32>() / samples.len() as f32 + 1e-12).log10()
}

const USUAL: Way = Way { speed: 1.25, softer: true, own_words: &[] };

#[test]
fn everything_written_is_said_as_a_person_would() {
    let own = [entry("PR", "pull request"), entry("Heart rate", "pulse")];
    let reader = Reader { words: &KNOWN, own: &own };
    for (text, said) in [
        ("It costs $3.50, or $1.2M.", "it costs three dollars and fifty cents or one point two million dollars"),
        ("3.5 GB in 120ms", "three point five gigabytes in one hundred twenty milliseconds"),
        ("5 km at 60km/h", "five kilometers at sixty kilometers per hour"),
        ("The API returns JSON.", "the API returns json"),
        ("Open 2 PRs in the US", "open two pull requests in the US"),
        ("My heart rate, please", "my pulse please"),
        ("see index.html", "see index dot HTML"),
        ("the end.Next one", "the end next one"),
        ("e.g. this, i.e. that", "for example this that is that"),
        ("On Dec. 25, 2025", "on december twenty five twenty twenty five"),
        ("https://www.example.com/a/b?c=1 now", "example dot com now"),
        ("The city.[12][3] It grew 20%.", "the city it grew twenty percent"),
        ("the 1980s and the 21st", "the nineteen eighties and the twenty first"),
        ("the 20th and the 33rd", "the twentieth and the thirty third"),
        ("GPT-4o and M4", "GPT four O and M four"),
        ("getUserName and InfoTransfer", "get user name and info transfer"),
        ("Dr. Smith vs. St. Mary", "dr smith versus saint mary"),
        ("café naïve", "cafe naive"),
        ("• First\n• Second", "first second"),
        ("at 9 a.m. sharp", "at nine AM sharp"),
        ("-5°C outside", "minus five degrees celsius outside"),
        ("it's Anna's; don't", "it's anna's don't"),
        ("0 or 21 or 100", "zero or twenty one or one hundred"),
        ("1,250,000 people", "one million two hundred fifty thousand people"),
        ("version 1.2.10", "version one point two point ten"),
        ("agent 007", "agent zero zero seven"),
        ("in 1999, 2000, 2005, 1905, 1900 and 2025", "in nineteen ninety nine two thousand two thousand five nineteen oh five nineteen hundred and twenty twenty five"),
        ("at 3:45 or 9:05", "at three forty five or nine oh five"),
        ("on 2025-12-25 or 12/25/2025", "on december twenty fifth twenty twenty five or december twenty fifth twenty twenty five"),
        ("1/2 or 3/4", "one half or three quarters"),
        ("open 24/7", "open twenty four seven"),
        ("10-20 of them", "ten to twenty of them"),
        ("call 555-0199 or 415-555-0199", "call five five five zero one nine nine or four one five five five five zero one nine nine"),
        ("1920x1080", "nineteen twenty by ten eighty"),
    ] {
        assert_eq!(reader.said(text).to_lowercase(), said.to_lowercase(), "{text}");
    }
    assert_eq!(joined("99:"), None);
}

#[test]
fn small_words_follow_their_neighbours() {
    assert_eq!(phonemes("The apple"), "ði ˈæpᵊl.");
    assert_eq!(phonemes("The pear"), "ðə pˈɛɹ.");
    assert!(phonemes("I have read it").contains("ɹˈɛd"));
    assert!(phonemes("I read it").contains("ɹˈid"));
    assert!(phonemes("We record a record").ends_with("ɹəkˈɔɹd ɐ ɹˈɛkəɹd."));
}

#[test]
fn a_word_without_an_entry_leans_on_the_one_it_comes_from() {
    let said = |word: &str| spelled(&KNOWN.say(word)).replace(['ˈ', 'ˌ'], "");
    for (word, stem, ending) in [("repos", "repo", "z"), ("rebasing", "rebase", "ɪŋ"), ("anna's", "anna", "z"), ("they'd", "they", "d"), ("it'll", "it", "l")] {
        let (whole, mut start) = (said(word), said(stem));
        // What follows can soften the last sound, as in "it" and "it'll".
        start.pop();
        assert!(whole.ends_with(ending) && whole.starts_with(&start), "{word} is {whole}, and {stem} begins with {start}");
    }
}

#[test]
fn headings_paragraphs_and_wrapped_lines_are_told_apart() {
    use Gap::*;
    for (text, gaps) in [
        ("A title\n\nBody text here.\n\nMore of it.", &[Short, Paragraph, None][..]),
        ("What the old gardener told me about the trees\n\nBody text here.\n\nMore of it.", &[Short, Paragraph, None]),
        ("One paragraph.\nAnother one.", &[Paragraph, None]),
        ("This text was broken into lines by a program that\nlikes narrow columns, so these are not paragraphs\nat all but one sentence.", &[None]),
        ("The first line of a letter is this one, and it is\nlong enough. The second one follows at once, as it\nshould. This one is the last.\n\nAnother thought.", &[None, Paragraph, None]),
    ] {
        assert_eq!(split(text).iter().map(|part| part.gap).collect::<Vec<_>>(), gaps, "{text}");
    }
}

/// Everything that is true of any text, whatever is in it.
fn check(text: &str) {
    let parts = split(text);
    let kept: String = parts.iter().map(|part| &text[part.range.clone()]).collect::<String>().split_whitespace().collect();
    assert_eq!(kept, text.split_whitespace().collect::<String>(), "something got lost in {text:?}");
    let reader = Reader { words: &KNOWN, own: &[] };
    let mut last = 0;
    for part in &parts {
        assert!(part.range.len() <= 304, "a part has {} bytes", part.range.len());
        assert_eq!(part.start16, length16(&text[..part.range.start]));
        let end = part.start16 + length16(&text[part.range.clone()]);
        for piece in reader.pieces(text, part) {
            assert!(piece.sounds.len() <= LONGEST, "more than the voice takes at once");
            for word in &piece.words {
                assert!(word.letters.start >= last.max(part.start16) && word.letters.end <= end && !word.letters.is_empty(), "{:?} in {text:?}", word.letters);
                assert!(word.sounds.end <= piece.sounds.len() && word.sounds.start <= word.sounds.end);
                last = word.letters.end;
            }
        }
    }
}

#[test]
fn any_text_is_cut_into_parts_that_lose_nothing_and_point_back_at_their_letters() {
    const WRITTEN: &[&str] = &[
        "word", "Heart", "naïve", "“quoted”", "it’s", "日本語", "👋", "5", "$3.50", "km", "12:30", "(or", "not)", "end.", "Really?", "yes,", "no;", "—", "e.g.", "Dr.", "x²", "a/b", "[12]", "HTTP", "…",
    ];
    many(400, |dice| {
        let long = if dice.below(8) == 0 { 700 } else { 40 };
        let mut text = String::new();
        for _ in 0..1 + dice.below(long) {
            text += dice.one(WRITTEN);
            text += dice.one(&[" ", " ", " ", " ", " ", " ", "  ", "\n", "\n\n", ". ", "\u{a0}"]);
        }
        check(&text);
    });
    for text in ["x".repeat(5000), "数".repeat(900), "word ".repeat(400), "1234567890 ".repeat(200)] {
        check(&text);
    }
    assert_eq!(letters("👋 Hello, “big” world — it’s 5 km away!\n\nNext one."), ["Hello", "big", "world", "it’s", "5", "km", "away", "Next", "one"]);
}

#[test]
fn the_first_part_is_short_so_that_the_voice_starts_at_once() {
    many(100, |dice| {
        let text: String = (0..30).map(|_| ["This is one of several sentences. ", "Some are short. ", "Others carry on for a while, with a comma, until they stop. "][dice.below(3)]).collect();
        assert!(split(&text)[0].range.len() <= 100);
    });
}

#[test]
fn strange_marks_never_break_it() {
    const MARKS: &[&str] = &[
        "", " ", "\n\n\n", "...", "[1]", "$", "$.", "-", "--", "1.", ".5", "1,,2", "°C", "5°", "'", "''s", "a/b/", "@", "🎉🎉", "日本語", "\u{fffc}", "e\u{301}", "9999999999999999999999", "0x", "1x", "::", "1:2:3:4", "3-", "$1.2.3", "1/0", "é-\n",
    ];
    for a in MARKS {
        for b in MARKS {
            [format!("{a}{b}"), format!("{a} {b}"), format!("word{a}{b}word")].iter().for_each(|text| check(text));
        }
    }
}

#[test]
fn shouted_words_with_an_apostrophe_are_read() {
    let mut texts: Vec<String> = ["O'BRIEN", "IT'S", "NASA'S", "ROCK'N'ROLL", "BCD'FG", "L'ÉTÉ", "Y'ALL'D'VE", "X'Y'Z"].map(String::from).to_vec();
    // Every way to put capitals, small letters and apostrophes in five places.
    for mut n in 0..4usize.pow(5) {
        texts.push((0..5).map(|_| (["K", "a", "'", "E"][n % 4], n /= 4).0).collect());
    }
    for text in &texts {
        let said: usize = pieces(text).iter().map(|piece| piece.sounds.len()).sum();
        assert!(said > 0 || !text.contains(char::is_alphanumeric), "{text} is silent");
    }
    assert_eq!(phonemes("TODAY'S NEWS"), phonemes("today's news"));
    assert_eq!(phonemes("DON'T PANIC"), phonemes("don't panic"));
}

/// How long each word is, in steps of 25 ms, and how loud. A person has listened to these.
const HEARD: &[(usize, i32)] =
    &[(2, -32), (9, -24), (9, -21), (6, -25), (2, -36), (11, -24), (9, -24), (2, -32), (10, -27), (10, -26), (7, -30), (18, -30), (5, -20), (2, -32), (19, -40)];

#[test]
fn heart_sounds_as_it_did_when_a_person_listened() {
    let spoken = say("The first warm week of spring brings the cherry trees into flower, all at once.", &USUAL);
    let heard: Vec<_> = spoken.iter().flat_map(|one| one.words.iter().map(|(place, _)| (place.len().div_ceil(STEP), loudness(&one.samples[place.clone()]).round() as i32))).collect();
    let is_near = heard.len() == HEARD.len() && heard.iter().zip(HEARD).all(|(now, then)| now.0.abs_diff(then.0) <= 1 && now.1.abs_diff(then.1) <= 1);
    assert!(is_near, "{heard:?}");
}

#[test]
fn every_word_is_heard_where_it_lights_up() {
    let text = "Older trees flower first, and nobody knows why.\n\nA single night of rain can bring the petals down.";
    for speed in [0.75, 1.25, 2.0] {
        let spoken = say(text, &Way { speed, ..USUAL });
        let units: Vec<u16> = text.encode_utf16().collect();
        let said: Vec<_> = spoken.iter().flat_map(|one| &one.words).map(|(_, letters)| String::from_utf16_lossy(&units[letters.clone()])).collect();
        assert_eq!(said, text.split_whitespace().map(|word| word.trim_matches([',', '.'])).collect::<Vec<_>>());
        for one in &spoken {
            assert!(one.samples.iter().all(|v| v.is_finite() && v.abs() < 0.99), "it crackles");
            let places: Vec<&Range<usize>> = one.words.iter().map(|(place, _)| place).collect();
            assert!(places.windows(2).all(|two| two[0].end <= two[1].start), "{places:?}");
            for place in places {
                assert!(place.end <= one.samples.len() && place.len() > RATE / 50, "{place:?} of {}", one.samples.len());
                let loudest = one.samples[place.clone()].chunks(STEP).map(loudness).fold(f32::MIN, f32::max);
                assert!(loudest > -45.0, "{place:?} is silent: {loudest} dB");
            }
        }
    }
}

#[test]
fn speed_and_own_words_and_the_softer_sound_change_what_is_heard() {
    let text = "Nguyen walked along the river until the first houses came into view.";
    let usual = say(text, &USUAL);
    let ratio = length(&say(text, &Way { speed: 0.75, ..USUAL })) / length(&say(text, &Way { speed: 1.5, ..USUAL }));
    assert!((1.8..2.4).contains(&ratio), "half the speed takes {ratio} times as long");

    let own = |say: &str| [entry("Nguyen", say)];
    let (short, long) = (own("win"), own("a very much longer way to say it"));
    let [short, long] = [&short, &long].map(|own| length(&say(text, &Way { own_words: own, ..USUAL })));
    assert!(long > short + 0.5, "{short} s and {long} s");

    let hiss = |spoken: &[Spoken]| {
        let sound: Vec<f32> = spoken.iter().flat_map(|one| one.samples.iter().copied()).collect();
        loudness(&sound.windows(2).map(|two| two[1] - two[0]).collect::<Vec<_>>())
    };
    assert!(hiss(&say(text, &Way { softer: false, ..USUAL })) > hiss(&usual) + 0.5);
    let again = say(text, &USUAL);
    assert!(usual.iter().zip(&again).all(|(a, b)| a.samples == b.samples), "the same text sounds the same every time");
}

#[test]
fn a_damaged_voice_is_noticed() {
    many(60, |dice| {
        assert!(Voice::new(&VOICE[..dice.below(VOICE.len())]).is_none());
        // Without its last words it is still a dictionary, and those are said by their letters.
        if let Some(words) = Words::new(&WORDS[..dice.below(WORDS.len())]) {
            assert!(["a", "spring", "zygote"].iter().all(|word| !words.say(word).is_empty()));
        }
    });
    assert!(Voice::new(b"").is_none() && Words::new(b"").is_none() && Words::new(&WORDS[..1000]).is_none());
    let nowhere = Heart::new("nowhere".into()).wake().unwrap_err();
    assert!(nowhere.starts_with("The voice is missing"), "{nowhere}");
}

#[test]
fn the_tone_keeps_speech_and_drops_rumble_and_hiss() {
    let change = |hz: f32, softer: bool| {
        let mut wave: Vec<f32> = (0..RATE).map(|n| 0.2 * (TAU * hz * n as f32 / RATE as f32).sin()).collect();
        let before = loudness(&wave);
        Tone::new(softer).shape(&mut wave);
        loudness(&wave[RATE / 2..]) - before
    };
    assert!(change(20.0, false) < -15.0);
    assert!(change(400.0, false).abs() < 0.5);
    assert!((-9.0..-4.0).contains(&change(8000.0, false)));
    assert!(change(4500.0, true) < change(4500.0, false) - 2.0);
}

#[test]
fn quiet_ends_are_found_and_no_piece_begins_or_ends_with_a_click() {
    many(100, |dice| {
        let (start, long) = (dice.below(9000), 1000 + dice.below(9000));
        let mut wave = vec![0.0; start + long + dice.below(9000)];
        wave[start..start + long].fill(0.3);
        let (from, to) = audible(&wave).expect("there is sound");
        assert!(from == start && (start + long..=start + long + RATE / 200).contains(&to), "{from}..{to} for {start}..{}", start + long);
        fade_edges(&mut wave[start..start + long]);
        assert_eq!((wave[start], wave[start + long - 1]), (0.0, 0.0));
        assert_eq!(wave[start + long / 2], 0.3);
    });
    assert_eq!(audible(&[0.0; 999]), None);
    fade_edges(&mut []);
}

#[test]
fn the_breath_has_the_right_strength() {
    let mut out = vec![0.0; 50_000];
    Breath(7).fill(&mut out);
    let mean = out.iter().sum::<f32>() / 5e4;
    let spread = out.iter().map(|v| v * v).sum::<f32>() / 5e4;
    assert!(mean.abs() < 0.02 && (spread - 1.0).abs() < 0.03, "{mean} {spread}");
}

#[test]
fn the_arithmetic_is_right_for_every_shape() {
    many(60, |dice| {
        let (m, k, n) = (dice.below(20), dice.below(20), dice.below(20));
        let mut some = |count: usize| (0..count).map(|_| dice.level()).collect::<Vec<f32>>();
        let (a, b, start) = (some(m * k), some(k * n), some(m * n));
        let mut out = start.clone();
        add_product(&a, &b, &mut out, m, k, n);
        for i in 0..m * n {
            let sum: f32 = (0..k).map(|j| a[i / n * k + j] * b[j * n + i % n]).sum();
            assert!((out[i] - start[i] - sum).abs() < 1e-4, "{m} x {k} x {n}");
        }
    });
    for (size, hop) in [(600, 150), (150, 75)] {
        let mut dice = Dice(1);
        let sound: Vec<f32> = (0..size * 8).map(|_| dice.level()).collect();
        let there = Spectrum::new(size, hop);
        let seen: Rows = there.analyse(&sound);
        let back = there.synthesise(&seen);
        assert!(back.len() >= sound.len() && back.iter().zip(&sound).all(|(a, b)| (a - b).abs() < 1e-3), "there and back changes the sound");
    }
}
