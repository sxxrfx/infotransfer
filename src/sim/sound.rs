//! A pretend voice and pretend speakers. Every word is a sound of its own, so
//! a test can tell which words were heard, and when.

use super::{APP, fibers, mac};
use crate::player::{Output, Queue, Stretch};
use crate::speaker::{Speaker, Spoken, Way};
use crate::text::Part;
use crate::voice::RATE;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// How long a word takes at speed 1, in samples.
pub const WORD: usize = RATE / 5;
/// How long the speakers take from one round to the next.
const ROUND: usize = RATE / 100;
const LOWEST: f32 = 0.1;
const STEP: f32 = 2e-5;

#[derive(Default)]
pub struct Sound {
    /// How the speakers behave: how long they take to start, whether that never ends, how often they refuse, and so on.
    pub slow: u64,
    pub hangs: bool,
    pub refuses: usize,
    pub is_dead: bool,
    pub delay: Duration,
    pub has_moved: bool,
    /// How long the voice takes for a part, and whether it is there at all.
    pub voice: u64,
    pub is_missing: bool,
    pub starts: usize,
    pub is_playing: bool,
    pub played_at_exit: bool,
    /// Every word that was made.
    pub words: Vec<String>,
    /// Equal samples in a row: when, how loud, and how many.
    played: Vec<(u64, f32, usize)>,
}

/// A word that was heard.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub word: String,
    /// In seconds.
    pub at: f64,
    pub long: f64,
}

impl Sound {
    fn play(&mut self, at: u64, samples: &[f32]) {
        for (i, v) in samples.iter().enumerate() {
            match self.played.last_mut() {
                Some((_, level, count)) if level == v => *count += 1,
                _ => self.played.push((at + (i * 1_000_000_000 / RATE) as u64, *v, 1)),
            }
        }
    }

    /// The words that left the speakers, without what was only faded out.
    pub fn heard(&self) -> Vec<Heard> {
        let mut out: Vec<(usize, Heard)> = vec![];
        for (at, level, count) in &self.played {
            let number = ((level - LOWEST) / STEP).round();
            if number < 0.0 || (LOWEST + number * STEP - level).abs() > STEP / 8.0 || *count < RATE / 500 {
                continue;
            }
            let (number, long) = (number as usize, *count as f64 / RATE as f64);
            match out.last_mut() {
                Some((last, heard)) if *last == number => heard.long += long,
                _ => out.push((number, Heard { word: self.words[number].clone(), at: *at as f64 / 1e9, long })),
            }
        }
        out.into_iter().map(|(_, heard)| heard).collect()
    }

    /// How many words the voice has made.
    pub fn made(&self) -> usize {
        self.words.len()
    }

    /// Whether anything left the speakers from some moment on, in nanoseconds.
    pub fn is_silent_since(&self, moment: u64) -> bool {
        self.played.iter().rev().take_while(|(at, _, count)| at + (count * 1_000_000_000 / RATE) as u64 > moment).all(|(_, level, _)| *level == 0.0)
    }
}

#[derive(Default)]
pub struct Speakers(Option<Arc<std::sync::atomic::AtomicBool>>);

impl Output for Speakers {
    fn start(&mut self, queue: &Arc<Queue>) -> Result<(), String> {
        use std::sync::atomic::Ordering::Relaxed;
        self.stop();
        fibers::sleep(mac(|m| {
            m.sound.starts += 1;
            m.sound.slow
        }));
        while mac(|m| m.sound.hangs) {
            fibers::sleep(10_000_000);
        }
        let refuses = mac(|m| {
            m.sound.has_moved = false;
            let refuses = m.sound.refuses > 0;
            m.sound.refuses = m.sound.refuses.saturating_sub(1);
            refuses
        });
        if refuses {
            return Err("refused".into());
        }
        let (on, queue) = (Arc::new(std::sync::atomic::AtomicBool::new(true)), queue.clone());
        self.0 = Some(on.clone());
        mac(|m| m.sound.is_playing = true);
        fibers::spawn(APP, move || {
            let (mut out, plain) = ([0.0; ROUND], Stretch::new(RATE));
            let mut next = fibers::now();
            while on.load(Relaxed) {
                if !mac(|m| m.sound.is_dead) {
                    queue.fill(&mut out, &plain, Duration::ZERO);
                    mac(|m| m.sound.play(next, &out));
                }
                next += (ROUND * 1_000_000_000 / RATE) as u64;
                fibers::sleep(next.saturating_sub(fibers::now()));
            }
        });
        Ok(())
    }
    fn stop(&mut self) {
        if let Some(on) = self.0.take() {
            on.store(false, std::sync::atomic::Ordering::Relaxed);
            mac(|m| m.sound.is_playing = false);
        }
    }
    fn has_moved(&self) -> bool {
        mac(|m| m.sound.has_moved)
    }
    fn delay(&self) -> Duration {
        mac(|m| m.sound.delay)
    }
}

pub struct Heart(bool);

impl Heart {
    pub fn new(_: PathBuf) -> Self {
        Heart(false)
    }
}

impl Speaker for Heart {
    fn wake(&mut self) -> Result<(), String> {
        if !self.0 {
            fibers::sleep(30_000_000);
            if mac(|m| m.sound.is_missing) {
                return Err("The voice is missing from the app.".into());
            }
            self.0 = true;
        }
        Ok(())
    }

    fn say(&mut self, text: &str, part: &Part, way: &Way) -> Result<Vec<Spoken>, String> {
        self.wake()?;
        fibers::sleep(mac(|m| m.sound.voice));
        let long = (WORD as f32 / way.speed) as usize;
        let (mut samples, mut words, mut at) = (vec![], vec![], part.start16);
        for word in text[part.range.clone()].split([' ', '\n']) {
            if word.is_ascii() && !word.is_empty() {
                let own = way.own_words.iter().find(|own| own.word == word);
                let said = own.map_or(word, |own| &own.say).to_string();
                let level = mac(|m| {
                    m.sound.words.push(said);
                    LOWEST + (m.sound.words.len() - 1) as f32 * STEP
                });
                words.push((samples.len()..samples.len() + long, at..at + word.len()));
                samples.resize(samples.len() + long, level);
            }
            at += word.encode_utf16().count() + 1;
        }
        Ok(if words.is_empty() { vec![] } else { vec![Spoken { samples, words }] })
    }

    fn rest(&mut self) {
        self.0 = false;
    }
}
