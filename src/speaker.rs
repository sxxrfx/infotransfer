//! Turns one part of a text into finished sound, with the moment of every word.

use crate::settings::Settings;
use crate::sound::{Breath, Tone, audible, fade_edges};
use crate::text::{Part, Reader};
use crate::voice::{RATE, STEP, Voice};
use crate::words::Words;
use std::ffi::c_void;
use std::ops::Range;
use std::path::PathBuf;
use std::ptr::null_mut;

pub struct Spoken {
    pub samples: Vec<f32>,
    /// Where each word starts in `samples`, and its letters in the text.
    pub words: Vec<(usize, Range<usize>)>,
}

pub trait Speaker: Send {
    fn say(&mut self, text: &str, part: &Part, settings: &Settings) -> Result<Vec<Spoken>, String>;
    /// Gives back memory until the next reading.
    fn rest(&mut self) {}
    /// Loads what the next reading needs.
    fn wake(&mut self) -> Result<(), String> {
        Ok(())
    }
}

#[link(name = "compression")]
unsafe extern "C" {
    fn compression_decode_buffer(out: *mut u8, room: usize, packed: *const u8, size: usize, scratch: *mut c_void, kind: u32) -> usize;
}

/// The app holds its files compressed with Apple's LZFSE; `data/` holds them plain.
fn unpacked(file: Vec<u8>) -> Vec<u8> {
    const LZFSE: u32 = 0x801;
    if !file.starts_with(b"bvx") {
        return file;
    }
    let mut out = vec![0; file.len() * 2];
    // SAFETY: the call reads `file` and writes at most `out.len()` bytes.
    let size = unsafe { compression_decode_buffer(out.as_mut_ptr(), out.len(), file.as_ptr(), file.len(), null_mut(), LZFSE) };
    out.truncate(size);
    out
}

/// The voice "Heart".
pub struct Heart {
    folder: PathBuf,
    awake: Option<(Voice, Words)>,
    tone: Option<(bool, Tone)>,
}

impl Heart {
    /// `folder` holds `voice.bin` and `words.bin`.
    pub fn new(folder: PathBuf) -> Self {
        Heart { folder, awake: None, tone: None }
    }
}

impl Speaker for Heart {
    fn wake(&mut self) -> Result<(), String> {
        if self.awake.is_none() {
            let missing = |_| "The voice is missing from the app. Please copy InfoTransfer to this Mac again.".to_string();
            let damaged = || "The voice file is damaged. Please copy InfoTransfer to this Mac again.".to_string();
            let read = |name| std::fs::read(self.folder.join(name)).map(unpacked).map_err(missing);
            let (voice, words) = (read("voice.bin")?, read("words.bin")?);
            let voice = Voice::new(&voice).ok_or_else(damaged)?;
            self.awake = Some((voice, Words::new(&words).ok_or_else(damaged)?));
        }
        Ok(())
    }

    fn say(&mut self, text: &str, part: &Part, settings: &Settings) -> Result<Vec<Spoken>, String> {
        self.wake()?;
        let Some((voice, words)) = &self.awake else { return Ok(vec![]) };
        if self.tone.as_ref().is_none_or(|(softer, _)| *softer != settings.softer) {
            self.tone = Some((settings.softer, Tone::new(settings.softer)));
        }
        let mut out = Vec::new();
        for piece in (Reader { words, own: &settings.own_words }).pieces(text, part) {
            let mut breath = Breath(0x5eed ^ (part.start16 as u64 + 1) << 20);
            let mut speech = voice.speak(&piece.sounds, settings.speed, &mut |b| breath.fill(b));
            if let Some((_, tone)) = &mut self.tone {
                tone.shape(&mut speech.samples);
            }
            let Some((first, last)) = audible(&speech.samples) else { continue };
            // A short natural breath stays at the end; longer quiet is ours to decide.
            let from = first.saturating_sub(RATE / 1000);
            let to = (last + (RATE as f32 * 0.28 / settings.speed) as usize).min(speech.samples.len());
            let mut samples = speech.samples[from..to].to_vec();
            fade_edges(&mut samples);
            let starts: Vec<usize> = speech
                .steps
                .iter()
                .scan(0, |at, steps| {
                    *at += steps * STEP;
                    Some(*at)
                })
                .collect();
            let place = |sound: usize| starts.get(sound).map_or(0, |s| s.saturating_sub(from)).min(samples.len());
            let words = piece.words.iter().map(|w| (place(w.sounds.start), w.letters.clone())).collect();
            out.push(Spoken { samples, words });
        }
        Ok(out)
    }

    fn rest(&mut self) {
        self.awake = None;
        self.tone = None;
    }
}
