//! Speaks a text into a WAV file and times it: say "Hello there" out.wav

use infotransfer::settings::Settings;
use infotransfer::speaker::{Heart, Speaker};
use infotransfer::text::split;
use infotransfer::voice::RATE;
use std::time::Instant;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let (text, path) = (&words[0], &words[1]);
    let mut heart = Heart::new("data".into());
    let started = Instant::now();
    heart.wake().expect("the voice in data/");
    println!("voice loaded in {:.1} ms", started.elapsed().as_secs_f64() * 1e3);
    let mut sound = Vec::new();
    for part in split(text) {
        let started = Instant::now();
        let spoken = heart.say(text, &part, &Settings::default()).expect("speech");
        let took = started.elapsed().as_secs_f64() * 1e3;
        let seconds = spoken.iter().map(|s| s.samples.len()).sum::<usize>() as f32 / RATE as f32;
        println!("{seconds:.2} s of speech in {took:.1} ms: {}", &text[part.range]);
        sound.extend(spoken.into_iter().flat_map(|s| s.samples));
    }
    let bytes: Vec<u8> = sound.iter().flat_map(|v| ((v * 32767.0) as i16).to_le_bytes()).collect();
    let size = |n: usize| (n as u32).to_le_bytes();
    let head = [&b"RIFF"[..], &size(36 + bytes.len()), b"WAVEfmt ", &size(16), &[1, 0, 1, 0], &size(RATE), &size(RATE * 2), &[2, 0, 16, 0], b"data", &size(bytes.len())];
    std::fs::write(path, [head.concat(), bytes].concat()).expect("write the file");
}
