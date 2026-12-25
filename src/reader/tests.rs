use super::*;
use crate::speaker::Spoken;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

/// Every word lasts a twentieth of a second.
const WORD: usize = RATE / 20;

struct Talker {
    slow: Duration,
}
impl Speaker for Talker {
    fn say(&mut self, text: &str, part: &Part, _: &Settings) -> Result<Vec<Spoken>, String> {
        std::thread::sleep(self.slow);
        let mut words = Vec::new();
        let mut at = part.start16;
        for word in text[part.range.clone()].split(' ') {
            if word.is_ascii() && !word.is_empty() {
                words.push((words.len() * WORD, at..at + word.len()));
            }
            at += word.len() + 1;
        }
        let samples = vec![0.3; words.len() * WORD];
        Ok(if words.is_empty() { vec![] } else { vec![Spoken { samples, words }] })
    }
}

/// Empties the queue twice as fast as real sound, unless told to misbehave.
#[derive(Default)]
struct Pretend {
    refuse: Arc<AtomicUsize>,
    dead: Arc<AtomicBool>,
    starts: Arc<AtomicUsize>,
    going: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
    heard: Arc<Mutex<Vec<f32>>>,
}
impl Output for Pretend {
    fn start(&mut self, queue: &Arc<Queue>) -> Result<(), String> {
        self.starts.fetch_add(1, SeqCst);
        if self.refuse.load(SeqCst) > 0 {
            self.refuse.fetch_sub(1, SeqCst);
            return Err("refused".into());
        }
        let (on, queue, dead, heard) = (Arc::new(AtomicBool::new(true)), queue.clone(), self.dead.clone(), self.heard.clone());
        let flag = on.clone();
        let thread = std::thread::spawn(move || {
            let (mut out, plain) = (vec![0.0; RATE / 100], crate::player::Stretch::new(RATE));
            while flag.load(SeqCst) {
                if !dead.load(SeqCst) {
                    queue.fill(&mut out, &plain, Duration::ZERO);
                    lock(&heard).extend(&out);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        self.going = Some((on, thread));
        Ok(())
    }
    fn stop(&mut self) {
        if let Some((on, thread)) = self.going.take() {
            on.store(false, SeqCst);
            thread.join().unwrap();
        }
    }
}

struct Bench {
    reader: Reader,
    refuse: Arc<AtomicUsize>,
    dead: Arc<AtomicBool>,
    starts: Arc<AtomicUsize>,
    heard: Arc<Mutex<Vec<f32>>>,
}

fn bench(slow: u64) -> Bench {
    let output = Pretend::default();
    let (refuse, dead, starts, heard) = (output.refuse.clone(), output.dead.clone(), output.starts.clone(), output.heard.clone());
    let timing = Timing { patience: Duration::from_millis(80), rest: Duration::from_millis(500), notice: Duration::from_millis(400) };
    let speaker = Box::new(Talker { slow: Duration::from_millis(slow) });
    let reader = Reader::new(speaker, Box::new(output), Arc::new(Queue::new(false)), Settings::default(), timing, || {});
    Bench { reader, refuse, dead, starts, heard }
}

impl Bench {
    fn status(&self) -> Status {
        self.reader.snapshot().status
    }
    #[track_caller]
    fn wait(&self, what: &str, done: impl Fn(&Snapshot) -> bool) {
        let since = Instant::now();
        while !done(&self.reader.snapshot()) {
            assert!(since.elapsed() < Duration::from_secs(5), "never: {what}; now {:?}", self.reader.snapshot());
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn wait_for(&self, status: Status) {
        self.wait(&format!("{status:?}"), |s| s.status == status);
    }
}

impl Reader {
    fn say(&self, text: &str) -> Result<(), String> {
        self.read(Passage::all(text), 0)
    }
}

const LINE: &str = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen";

#[test]
fn a_reading_starts_moves_through_its_words_and_ends() {
    let b = bench(0);
    b.reader.say("alpha beta gamma").unwrap();
    for letters in [0..5, 6..10, 11..16] {
        b.wait(&format!("{letters:?}"), |s| s.word == Some(letters.clone()));
    }
    b.wait_for(Status::Idle);
    assert_eq!(b.reader.snapshot().passage, None);
}

#[test]
fn reading_is_never_claimed_without_sound() {
    let b = bench(0);
    b.dead.store(true, SeqCst);
    b.reader.say(LINE).unwrap();
    let since = Instant::now();
    while b.reader.snapshot().notice.is_none() {
        assert_ne!(b.status(), Status::Reading);
        assert!(since.elapsed() < Duration::from_secs(3), "the user was never told");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(b.status(), Status::Idle);
    assert_eq!(b.starts.load(SeqCst), 2, "one more try before giving up");
}

#[test]
fn an_output_that_refuses_once_is_opened_again() {
    let b = bench(0);
    b.refuse.store(1, SeqCst);
    b.reader.say(LINE).unwrap();
    b.wait_for(Status::Reading);
    assert_eq!(b.reader.snapshot().notice, None);
}

#[test]
fn an_output_that_dies_midway_is_opened_again() {
    let b = bench(0);
    b.reader.say(&LINE.repeat(3)).unwrap();
    b.wait_for(Status::Reading);
    b.dead.store(true, SeqCst);
    b.wait("a second start", |_| b.starts.load(SeqCst) == 2);
    b.dead.store(false, SeqCst);
    let word = b.reader.snapshot().word;
    b.wait("the next word", |s| s.status == Status::Reading && s.word != word);
}

#[test]
fn a_notice_goes_away_by_itself_and_on_the_next_reading() {
    let b = bench(0);
    assert!(b.reader.say("  ").is_err());
    assert!(b.reader.snapshot().notice.is_some());
    b.reader.say(LINE).unwrap();
    assert_eq!(b.reader.snapshot().notice, None);
    b.reader.stop();
    b.reader.tell("Something.");
    b.wait("the notice to go", |s| s.notice.is_none());
}

#[test]
fn a_pause_carries_on_where_it_was() {
    let b = bench(0);
    b.reader.say(LINE).unwrap();
    b.wait("the third word", |s| s.word == Some(8..13));
    b.reader.toggle();
    b.wait_for(Status::Paused);
    std::thread::sleep(Duration::from_millis(450));
    assert_eq!(b.reader.snapshot().word, Some(8..13));
    b.reader.toggle();
    b.wait("the fourth word", |s| s.word == Some(14..18));
}

/// The loud and the silent stretches that were heard, in milliseconds.
fn stretches(heard: &[f32]) -> Vec<(bool, usize)> {
    let mut out: Vec<(bool, usize)> = Vec::new();
    for v in heard {
        match out.last_mut() {
            Some((loud, length)) if *loud == (*v != 0.0) => *length += 1,
            _ => out.push((*v != 0.0, 1)),
        }
    }
    out.iter().map(|(loud, length)| (*loud, length * 1000 / RATE)).filter(|(_, ms)| *ms > 1).collect()
}

#[test]
fn a_word_grows_into_its_page_without_a_break() {
    let page: Arc<str> = "Title\n\nzero one two three.\n\nfour five.".into();
    let b = bench(0);
    let passage = |range| Passage { text: page.clone(), range };
    b.reader.read(passage(12..15), 12).unwrap();
    b.wait("the word", |s| s.word == Some(12..15));
    assert!(b.reader.grow(passage(7..26), None));
    assert_eq!(b.reader.snapshot().word, Some(12..15), "the word goes on");
    b.wait("the next word", |s| s.word == Some(16..19));
    assert!(b.reader.grow(passage(0..38), None));
    b.wait("the last word", |s| s.word == Some(33..38));
    b.wait_for(Status::Idle);
    assert_eq!(b.reader.snapshot().at, 33);
    let heard = stretches(&lock(&b.heard));
    let loud: Vec<_> = heard.iter().filter(|s| s.0).collect();
    assert_eq!(loud.len(), 2, "{heard:?}");
    let quiet = heard[heard.iter().position(|s| s.0).unwrap() + 1].1;
    assert!((490..=510).contains(&quiet), "the silence between paragraphs: {heard:?}");
}

#[test]
fn a_selection_finds_its_place_in_the_page_while_it_is_read() {
    let b = bench(0);
    b.reader.say("two three\nfour").unwrap();
    b.wait("the second word", |s| s.word == Some(4..9));
    let page = "one two three\n\nfour five";
    let places = crate::page::find_again("two three\nfour", page, 0);
    assert!(b.reader.grow(Passage::all(page), places));
    assert_eq!(b.reader.snapshot().word, Some(8..13));
    b.wait("the word after the selection", |s| s.word == Some(20..24));
    b.wait_for(Status::Idle);
    assert!(!b.reader.grow(Passage::all(page), None), "an ended reading does not start again by itself");
}

#[test]
fn stopping_is_silent_at_once_and_drops_late_work() {
    let b = bench(60);
    let request = b.reader.begin();
    b.reader.stop();
    assert!(!b.reader.is_current(request), "Escape must cancel a capture under way");
    b.reader.say(LINE).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    b.reader.stop();
    assert_eq!(b.status(), Status::Idle);
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(b.status(), Status::Idle);
    assert!(lock(&b.heard).iter().all(|v| *v == 0.0), "a stopped reading must not be heard");
}

#[test]
fn a_newer_capture_makes_the_older_one_stale() {
    let b = bench(0);
    let (first, second) = (b.reader.begin(), b.reader.begin());
    assert!(!b.reader.is_current(first) && b.reader.is_current(second));
    b.reader.say(LINE).unwrap();
    assert!(!b.reader.is_current(second), "a late result must not interrupt a reading");
}

#[test]
fn quick_changes_of_mind_end_with_the_last_one() {
    let b = bench(3);
    for i in 0..30 {
        b.reader.say(&format!("text number {i} {LINE}")).unwrap();
        if i % 3 == 0 {
            b.reader.stop();
        }
        if i % 5 == 0 {
            b.reader.toggle();
        }
    }
    b.reader.say("the very last one").unwrap();
    b.wait_for(Status::Reading);
    assert_eq!(b.reader.snapshot().passage, Some(Passage::all("the very last one")));
    b.wait_for(Status::Idle);
}

#[test]
fn prepared_sound_waits_for_the_key_and_then_starts_at_once() {
    let b = bench(40);
    b.reader.prepare(Passage::all(LINE), 0);
    std::thread::sleep(Duration::from_millis(90));
    assert_eq!(b.status(), Status::Idle);
    assert!(lock(&b.heard).iter().all(|v| *v == 0.0));
    b.reader.say(LINE).unwrap();
    b.wait("a first sound", |s| s.first_sound.is_some());
    let first = b.reader.snapshot().first_sound.unwrap().heard;
    assert!(first < Duration::from_millis(30), "{first:?}");
    b.wait("the second word", |s| s.word == Some(4..7));
}

#[test]
fn a_new_speed_carries_on_from_the_same_word() {
    let b = bench(0);
    b.reader.say(LINE).unwrap();
    b.wait("the fifth word", |s| s.word == Some(19..23));
    b.reader.set(Settings { speed: 2.0, ..Default::default() });
    std::thread::sleep(Duration::from_millis(40));
    let word = b.reader.snapshot().word.map_or(0, |w| w.start);
    assert!((19..=28).contains(&word), "jumped to {word}");
    b.wait_for(Status::Idle);
}

#[test]
fn settings_that_do_not_change_the_sound_leave_the_reading_and_the_memory_alone() {
    let b = bench(0);
    b.reader.say("one two").unwrap();
    b.wait("the voice to rest", |s| s.status == Status::Idle && !s.awake);
    b.reader.set(Settings { speed: 1.5, ..Default::default() });
    std::thread::sleep(Duration::from_millis(50));
    assert!(!b.reader.snapshot().awake, "a changed setting must not load the voice");
}

#[test]
fn paragraphs_are_separated_by_real_silence() {
    let b = bench(0);
    b.reader.say("one two.\n\nthree four.").unwrap();
    b.wait_for(Status::Reading);
    b.wait_for(Status::Idle);
    let heard = lock(&b.heard);
    let first = heard.iter().position(|v| *v != 0.0).unwrap();
    let last = heard.iter().rposition(|v| *v != 0.0).unwrap();
    let quiet = heard[first..last].iter().filter(|v| **v == 0.0).count() as f32 / RATE as f32;
    assert!((quiet - 0.5).abs() < 0.02, "{quiet} seconds");
}

#[test]
fn text_the_voice_cannot_say_is_explained() {
    let b = bench(0);
    b.reader.say("日本語").unwrap();
    b.wait("a notice", |s| s.notice.as_deref().is_some_and(|n| n.contains("English")) && s.status == Status::Idle);
}

#[test]
fn a_long_text_flows_without_filling_memory() {
    let b = bench(0);
    b.reader.say(&format!("{LINE}. ").repeat(60)).unwrap();
    b.wait("the second paragraph's words", |s| s.word.as_ref().is_some_and(|w| w.start > 300));
    let waiting = b.reader.queue.written() - b.reader.queue.taken();
    assert!(waiting <= crate::player::ROOM as u64);
    b.reader.stop();
}
