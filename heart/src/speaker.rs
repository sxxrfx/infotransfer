//! Turns one part of a text into finished sound, with the moment of every word.

use crate::sound::{Breath, Tone, audible, fade_edges};
use crate::text::{Entry, Part, Reader};
use crate::voice::{RATE, STEP, Voice, hurry};
use crate::words::Words;
use std::ffi::c_void;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::{fs, io};

pub struct Spoken {
    pub samples: Vec<f32>,
    /// Where each word is in `samples`, and its letters in the text.
    pub words: Vec<(Range<usize>, Range<usize>)>,
}

/// How the user wants it said.
pub struct Way<'a> {
    pub speed: f32,
    pub softer: bool,
    pub own_words: &'a [Entry],
}

pub trait Speaker: Send {
    fn say(&mut self, text: &str, part: &Part, way: &Way) -> Result<Vec<Spoken>, String>;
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

/// The app holds its files compressed with Apple's LZFSE, the voice in parts
/// of this size that are opened side by side.
const PART: usize = 2 << 20;

fn unpack(file: &[u8], out: &mut [u8]) -> usize {
    const LZFSE: u32 = 0x801;
    // SAFETY: the call reads `file` and writes at most `out.len()` bytes.
    unsafe { compression_decode_buffer(out.as_mut_ptr(), out.len(), file.as_ptr(), file.len(), null_mut(), LZFSE) }
}

fn read_words(folder: &Path) -> io::Result<Vec<u8>> {
    let file = fs::read(folder.join("words.bin"))?;
    if !file.starts_with(b"bvx") {
        return Ok(file);
    }
    let mut out = vec![0; file.len() * 2];
    let size = unpack(&file, &mut out);
    out.truncate(size);
    Ok(out)
}

fn read_voice(folder: &Path) -> io::Result<Vec<u8>> {
    let parts: Vec<PathBuf> = (0..10).map(|i| folder.join(format!("voice.{i}"))).take_while(|part| part.exists()).collect();
    if parts.is_empty() {
        return fs::read(folder.join("voice.bin"));
    }
    let mut out = vec![0; parts.len() * PART];
    let sizes = std::thread::scope(|scope| {
        let reading: Vec<_> = parts
            .iter()
            .zip(out.chunks_mut(PART))
            .map(|(part, out)| {
                scope.spawn(move || {
                    hurry();
                    Ok(unpack(&fs::read(part)?, out))
                })
            })
            .collect();
        reading.into_iter().map(|part| part.join().unwrap()).collect::<io::Result<Vec<usize>>>()
    })?;
    out.truncate(sizes.iter().sum());
    Ok(out)
}

/// The voice "Heart".
pub struct Heart {
    folder: PathBuf,
    awake: Option<(Voice, Words)>,
    tone: Option<(bool, Tone)>,
}

impl Heart {
    /// `folder` holds the voice and `words.bin`.
    pub fn new(folder: PathBuf) -> Self {
        Heart { folder, awake: None, tone: None }
    }
}

impl Speaker for Heart {
    fn wake(&mut self) -> Result<(), String> {
        if self.awake.is_none() {
            let missing = |_| "The voice is missing from the app. Please copy InfoTransfer to this Mac again.".to_string();
            let damaged = || "The voice file is damaged. Please copy InfoTransfer to this Mac again.".to_string();
            let folder = &self.folder;
            let (voice, words) = std::thread::scope(|scope| {
                let words = scope.spawn(|| {
                    hurry();
                    Words::new(&read_words(folder).map_err(missing)?).ok_or_else(damaged)
                });
                let voice = read_voice(folder).map_err(missing).and_then(|file| Voice::new(&file).ok_or_else(damaged));
                (voice, words.join().unwrap())
            });
            self.awake = Some((voice?, words?));
        }
        Ok(())
    }

    fn say(&mut self, text: &str, part: &Part, way: &Way) -> Result<Vec<Spoken>, String> {
        self.wake()?;
        let Some((voice, words)) = &self.awake else { return Ok(vec![]) };
        if self.tone.as_ref().is_none_or(|(softer, _)| *softer != way.softer) {
            self.tone = Some((way.softer, Tone::new(way.softer)));
        }
        let mut out = Vec::new();
        for piece in (Reader { words, own: way.own_words }).pieces(text, part) {
            let mut breath = Breath(0x5eed ^ (part.start16 as u64 + 1) << 20);
            let mut speech = voice.speak(&piece.sounds, way.speed, &mut |b| breath.fill(b));
            if let Some((_, tone)) = &mut self.tone {
                tone.shape(&mut speech.samples);
            }
            let Some((first, last)) = audible(&speech.samples) else { continue };
            // A short natural breath stays at the end; longer quiet is ours to decide.
            let from = first.saturating_sub(RATE / 1000);
            let to = (last + (RATE as f32 * 0.28 / way.speed) as usize).min(speech.samples.len());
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
            let words = piece.words.iter().map(|w| (place(w.sounds.start)..place(w.sounds.end), w.letters.clone())).collect();
            out.push(Spoken { samples, words });
        }
        Ok(out)
    }

    fn rest(&mut self) {
        self.awake = None;
        self.tone = None;
    }
}
