use super::*;
use crate::words::spelled;

fn words() -> Words {
    Words::new(include_bytes!("../../data/words.bin")).expect("the dictionary opens")
}

/// What is said, as words, ignoring how each one sounds.
fn read(text: &str) -> String {
    let words = words();
    let own = [Entry { word: "PR".into(), say: "pull request".into() }, Entry { word: "Heart rate".into(), say: "pulse".into() }];
    let reader = Reader { words: &words, own: &own };
    let mut out = Vec::new();
    for part in split(text) {
        for token in reader.tokens(&text[part.range.clone()], part.start16) {
            for say in token.says {
                out.push(match say {
                    Say::Word(w) => w,
                    Say::Letters(l) => l.to_uppercase(),
                });
            }
        }
    }
    out.join(" ")
}

fn phonemes(text: &str) -> String {
    let words = words();
    let reader = Reader { words: &words, own: &[] };
    let pieces = split(text).into_iter().flat_map(|p| reader.pieces(text, &p));
    pieces.map(|p| spelled(&p.sounds)).collect::<Vec<_>>().join("|")
}

#[test]
fn everyday_writing_is_read_as_a_person_would() {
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
        ("GPT-4o and M4", "GPT four O and M four"),
        ("getUserName and InfoTransfer", "get user name and info transfer"),
        ("Dr. Smith vs. St. Mary", "dr smith versus saint mary"),
        ("café naïve", "cafe naive"),
        ("• First\n• Second", "first second"),
        ("at 9 a.m. sharp", "at nine AM sharp"),
        ("-5°C outside", "minus five degrees celsius outside"),
        ("it's Anna's; don't", "it's anna's don't"),
    ] {
        assert_eq!(read(text).to_lowercase(), said.to_lowercase(), "{text}");
    }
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
fn every_word_points_back_at_its_letters() {
    let text = "👋 Hello, “big” world — it’s 5 km away!\n\nNext one.";
    let units: Vec<u16> = text.encode_utf16().collect();
    let words = words();
    let reader = Reader { words: &words, own: &[] };
    let lit: Vec<String> = split(text)
        .iter()
        .flat_map(|p| reader.pieces(text, p))
        .flat_map(|p| p.words)
        .map(|w| String::from_utf16(&units[w.letters]).expect("whole letters"))
        .collect();
    assert_eq!(lit, ["Hello", "big", "world", "it’s", "5", "km", "away", "Next", "one"]);
}

#[test]
fn paragraphs_headings_and_wrapped_lines_are_told_apart() {
    let gaps = |text: &str| split(text).iter().map(|p| p.gap).collect::<Vec<_>>();
    assert_eq!(gaps("A title\n\nBody text here.\n\nMore of it."), [Gap::Short, Gap::Paragraph, Gap::None]);
    assert_eq!(gaps("One paragraph.\nAnother one."), [Gap::Paragraph, Gap::None]);
    let wrapped = "This text was broken into lines by a program that\nlikes narrow columns, so these are not paragraphs\nat all but one sentence.";
    assert_eq!(split(wrapped).last().map(|p| p.gap), Some(Gap::None));
    assert!(split(wrapped).iter().all(|p| p.gap == Gap::None));
}

#[test]
fn long_text_is_cut_without_losing_anything() {
    let sentence = "This is a sentence of some length that carries on, with a comma or two, until it stops. ";
    let run_on = "word ".repeat(400);
    for text in [sentence.repeat(50), run_on, "x".repeat(5000), "数".repeat(900), "1234567890 ".repeat(200)] {
        let parts = split(&text);
        let kept: String = parts.iter().map(|p| &text[p.range.clone()]).collect::<String>().split_whitespace().collect();
        assert_eq!(kept, text.split_whitespace().collect::<String>());
        assert!(parts.iter().all(|p| p.range.len() <= MOST + 4), "a part is too long");
        let words = words();
        let reader = Reader { words: &words, own: &[] };
        for piece in parts.iter().flat_map(|p| reader.pieces(&text, p)) {
            assert!(piece.sounds.len() <= LONGEST);
            assert!(piece.words.iter().all(|w| w.sounds.end <= piece.sounds.len()));
        }
    }
    assert!(split(&sentence.repeat(50))[0].range.len() <= FIRST);
}

#[test]
fn strange_text_never_breaks_the_reader() {
    let marks = ["", " ", "\n\n\n", "...", "[1]", "$", "$.", "-", "--", "1.", ".5", "1,,2", "°C", "5°", "'", "''s", "a/b/", "@", "🎉🎉", "日本語", "\u{fffc}", "e\u{301}", "9999999999999999999999", "0x", "1x", "::", "1:2:3:4", "3-", "$1.2.3", "1/0", "é-\n"];
    let words = words();
    let reader = Reader { words: &words, own: &[] };
    for a in marks {
        for b in marks {
            for text in [format!("{a}{b}"), format!("{a} {b}"), format!("word{a}{b}word")] {
                for part in split(&text) {
                    let size = text.encode_utf16().count();
                    assert!(reader.pieces(&text, &part).iter().flat_map(|p| &p.words).all(|w| w.letters.end <= size && !w.letters.is_empty()), "{text:?}");
                }
            }
        }
    }
}

#[test]
fn shouted_words_with_an_apostrophe_are_read() {
    let words = words();
    let reader = Reader { words: &words, own: &[] };
    let mut texts: Vec<String> = ["TODAY'S NEWS", "O'BRIEN", "DON'T PANIC", "IT'S", "NASA'S", "ROCK'N'ROLL", "BCD'FG", "L'ÉTÉ", "Y'ALL'D'VE", "X'Y'Z"].map(String::from).to_vec();
    // Every way to put capitals, small letters and apostrophes in five places.
    for mut n in 0..4usize.pow(5) {
        texts.push((0..5).map(|_| (["K", "a", "'", "E"][n % 4], n /= 4).0).collect());
    }
    for text in &texts {
        let said: usize = split(text).iter().flat_map(|part| reader.pieces(text, part)).map(|piece| piece.sounds.len()).sum();
        assert!(said > 0 || !text.contains(char::is_alphanumeric), "{text} is silent");
    }
    let sounds = |text: &str| split(text).iter().flat_map(|part| reader.pieces(text, part)).flat_map(|piece| piece.sounds).collect::<Vec<_>>();
    assert_eq!(sounds("TODAY'S NEWS"), sounds("today's news"));
    assert_eq!(sounds("DON'T PANIC"), sounds("don't panic"));
}
