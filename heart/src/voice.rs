//! Heart: turns phonemes into sound.
//!
//! This is the Paradee-8M network (a small StyleTTS 2 relative) written out by hand for one voice.
//! `tools/voice.py` packs its weights. Names such as "dec0" match that file.

use crate::math::*;
use std::collections::HashMap;

pub const RATE: usize = 24_000;
/// Samples per duration step, 25 ms.
pub const STEP: usize = 600;
pub const LONGEST: usize = 510;
/// Samples per frame of the sound stage.
const FRAME: usize = 300;
const HARMONICS: f32 = 64.0;

/// Asks macOS for a fast core at once: someone is waiting for this thread.
pub fn hurry() {
    const USER_INTERACTIVE: u32 = 0x21;
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, priority: i32) -> i32;
    }
    // SAFETY: a plain call about the thread it is made on.
    unsafe {
        pthread_set_qos_class_self_np(USER_INTERACTIVE, 0);
    }
}

pub struct Voice {
    weights: HashMap<String, Weight>,
    wide: Spectrum,
    fine: Spectrum,
}
struct Weight {
    /// The first dimension: the kernel size for convolutions.
    first: usize,
    values: Vec<f32>,
}

/// A weight as it is in the file.
struct Packed<'a> {
    name: String,
    kind: u8,
    first: usize,
    scale: &'a [u8],
    bytes: &'a [u8],
}

impl Packed<'_> {
    fn open(self) -> (String, Weight) {
        let floats = |bytes: &[u8]| -> Vec<f32> { bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect() };
        let scale = floats(self.scale);
        let values = match self.kind {
            0 => floats(self.bytes),
            1 => {
                let mut values = Vec::with_capacity(self.bytes.len());
                for (row, s) in self.bytes.chunks((self.bytes.len() / scale.len().max(1)).max(1)).zip(scale) {
                    values.extend(row.iter().map(|v| *v as i8 as f32 * s));
                }
                values
            }
            _ => {
                let mut values = Vec::with_capacity(self.bytes.len());
                for row in self.bytes.chunks(scale.len().max(1)) {
                    values.extend(row.iter().zip(&scale).map(|(v, s)| *v as i8 as f32 * s));
                }
                values
            }
        };
        (self.name, Weight { first: self.first, values })
    }
}

pub struct Speech {
    pub samples: Vec<f32>,
    /// How many steps each phoneme lasts, including the silent one at each end.
    pub steps: Vec<usize>,
}

impl Voice {
    /// Reads the packed voice. `None` means the file is damaged.
    pub fn new(file: &[u8]) -> Option<Self> {
        let mut rest = file.strip_prefix(b"VOX1")?;
        let mut take = |count: usize| -> Option<&[u8]> {
            let (head, tail) = rest.split_at_checked(count)?;
            rest = tail;
            Some(head)
        };
        let number = |bytes: &[u8]| u32::from_le_bytes(bytes.try_into().unwrap()) as usize;
        let mut packed = Vec::new();
        for _ in 0..number(take(4)?) {
            let length = take(1)?[0] as usize;
            let name = String::from_utf8(take(length)?.to_vec()).ok()?;
            let &[kind, dimensions] = take(2)? else { return None };
            let shape: Vec<usize> = take(dimensions as usize * 4)?.chunks(4).map(number).collect();
            let (first, last) = (*shape.first()?, *shape.last()?);
            let size = shape.iter().try_fold(1usize, |a, b| a.checked_mul(*b))?;
            let (scales, bytes) = match kind {
                0 => (0, size.checked_mul(4)?),
                1 => (first, size),
                _ => (last, size),
            };
            packed.push(Packed { name, kind, first, scale: take(scales * 4)?, bytes: take(bytes)? });
        }
        // The same amount of work for each of four threads.
        let share = file.len() / 4;
        let mut shares: Vec<Vec<Packed>> = vec![vec![]];
        let mut size = 0;
        for one in packed {
            if size > share {
                shares.push(vec![]);
                size = 0;
            }
            size += one.bytes.len();
            shares.last_mut()?.push(one);
        }
        let weights = std::thread::scope(|scope| {
            let unpacking: Vec<_> = shares
                .into_iter()
                .map(|share| {
                    scope.spawn(|| {
                        hurry();
                        share.into_iter().map(Packed::open).collect::<Vec<_>>()
                    })
                })
                .collect();
            unpacking.into_iter().flat_map(|share| share.join().unwrap()).collect()
        });
        Some(Self { weights, wide: Spectrum::new(600, 150), fine: Spectrum::new(150, 75) })
    }

    /// Speaks one stretch of phoneme numbers. `noise` gives the breath in the voice.
    pub fn speak(&self, phonemes: &[u8], speed: f32, noise: &mut dyn FnMut(&mut [f32])) -> Speech {
        let mut ids = vec![0usize];
        ids.extend(phonemes.iter().take(LONGEST).map(|p| *p as usize));
        ids.push(0);

        let (rhythm, tune) = self.read(&ids);
        let sigmoid_sum = |row: &[f32]| row.iter().map(|v| 1.0 / (1.0 + exp(-v))).sum::<f32>();
        let lengths = self.linear(&rhythm, "length");
        let steps: Vec<usize> = (0..ids.len())
            .map(|i| (sigmoid_sum(lengths.row(i)) / speed).round_ties_even().max(1.0) as usize)
            .collect();

        let sounds = self.letters(&ids).stretched(steps.iter().copied());
        let tune = self.both_ways(&tune.stretched(steps.iter().copied()), "tune");
        let pitch = self.contour(&tune, "f");
        let energy = self.contour(&tune, "n");
        let shape = self.shape(&sounds, &pitch, &energy);
        let mut breath = vec![0.0; shape.count() * FRAME];
        noise(&mut breath);
        Speech { samples: self.sound(&shape, &pitch.data, &breath), steps }
    }

    fn get(&self, name: &str) -> &[f32] {
        self.weights.get(name).map_or(&[], |w| &w.values)
    }
    fn linear(&self, x: &Rows, name: &str) -> Rows {
        linear(x, self.get(name), self.get(&format!("{name}.b")))
    }
    fn conv(&self, x: &Rows, name: &str) -> Rows {
        convolve(x, self.get(name), self.get(&format!("{name}.b")), self.weights[name].first)
    }
    fn norm(&self, x: &mut Rows, name: &str, epsilon: f32) {
        norm_rows(x, self.get(&format!("{name}.s")), self.get(&format!("{name}.t")), epsilon);
    }
    fn pick(&self, name: &str, ids: impl Iterator<Item = usize>, width: usize) -> Rows {
        let table = self.get(name);
        Rows { width, data: ids.flat_map(|i| &table[i * width..][..width]).copied().collect() }
    }
    fn both_ways(&self, x: &Rows, name: &str) -> Rows {
        let run = |way: &str| {
            let get = |part: &str| self.get(&format!("{name}.{part}{way}"));
            lstm(x, get("w"), get("r"), get("b"), way == "b")
        };
        std::thread::scope(|scope| {
            let forward = scope.spawn(|| {
                hurry();
                run("f")
            });
            let backward = run("b");
            Rows::beside(&[&forward.join().unwrap(), &backward])
        })
    }

    /// Understands the sentence: features for the length of each phoneme, and for its tune.
    fn read(&self, ids: &[usize]) -> (Rows, Rows) {
        let mut x = self.pick("word", ids.iter().copied(), 128);
        let place = self.pick("place", 0..ids.len(), 128);
        x.data.iter_mut().zip(&place.data).for_each(|(a, b)| *a += b);
        x.each().for_each(|row| row.iter_mut().zip(self.get("type")).for_each(|(a, b)| *a += b));
        self.norm(&mut x, "ln0", 1e-12);
        x = self.linear(&x, "widen");
        for _ in 0..6 {
            let mixed = self.attend(&x);
            x.data.iter_mut().zip(&mixed.data).for_each(|(a, b)| *a += b);
            self.norm(&mut x, "ln1", 1e-12);
            let mut wide = self.linear(&x, "ff1");
            gelu_tanh(&mut wide);
            let back = self.linear(&wide, "ff2");
            x.data.iter_mut().zip(&back.data).for_each(|(a, b)| *a += b);
            self.norm(&mut x, "ln2", 1e-12);
        }
        let style = Rows { width: 32, data: self.get("style").repeat(ids.len()) };
        let mut x = Rows::beside(&[&self.linear(&x, "narrow"), &style]);
        for name in ["d0", "d1", "d2"] {
            let mut next = self.both_ways(&x, name);
            self.norm(&mut next, name, 1e-5);
            x = Rows::beside(&[&next, &style]);
        }
        (self.both_ways(&x, "len"), x)
    }

    fn attend(&self, x: &Rows) -> Rows {
        const HEADS: usize = 4;
        let (count, size) = (x.count(), x.width / HEADS);
        let (q, k, v) = (self.linear(x, "q"), self.linear(x, "k"), self.linear(x, "v"));
        let part = |m: &Rows, head: usize| -> Vec<f32> {
            (0..count).flat_map(|t| &m.row(t)[head * size..][..size]).copied().collect()
        };
        let mut mixed = Rows::new(count, x.width);
        for head in 0..HEADS {
            let (q, k, v) = (part(&q, head), part(&k, head), part(&v, head));
            let across: Vec<f32> = (0..size).flat_map(|c| (0..count).map(move |t| (t, c))).map(|(t, c)| k[t * size + c]).collect();
            let mut scores = vec![0.0; count * count];
            add_product(&q, &across, &mut scores, count, size, count);
            for row in scores.chunks_exact_mut(count) {
                row.iter_mut().for_each(|s| *s /= (size as f32).sqrt());
                softmax(row);
            }
            let mut out = vec![0.0; count * size];
            add_product(&scores, &v, &mut out, count, count, size);
            for (row, out) in mixed.each().zip(out.chunks_exact(size)) {
                row[head * size..][..size].copy_from_slice(out);
            }
        }
        self.linear(&mixed, "o")
    }

    /// What each phoneme sounds like in context.
    fn letters(&self, ids: &[usize]) -> Rows {
        let mut x = self.pick("letter", ids.iter().copied(), 192);
        for name in ["t0", "t1", "t2"] {
            x = self.conv(&x, name);
            self.norm(&mut x, name, 1e-5);
            leaky(&mut x);
        }
        let mut x = self.linear(&self.both_ways(&x, "txt"), "asr1");
        gelu(&mut x);
        self.linear(&x, "asr2")
    }

    /// Two styled convolutions with a shortcut; doubles the length where the voice has a "pool".
    fn residual(&self, x: &Rows, name: &str) -> Rows {
        let part = |suffix: &str| format!("{name}.{suffix}");
        let norm = |x: &Rows, n: &str| {
            let mut x = norm_channels(x, self.get(&part(&format!("{n}.s"))), self.get(&part(&format!("{n}.t"))));
            leaky(&mut x);
            x
        };
        let doubles = self.weights.contains_key(&part("pool"));
        let mut main = norm(x, "n1");
        if doubles {
            main = unpool(&main, self.get(&part("pool")), self.get(&part("pool.b")));
        }
        let mut out = self.conv(&norm(&self.conv(&main, &part("c1")), "n2"), &part("c2"));
        let mut add = |side: &Rows| {
            out.data.iter_mut().zip(&side.data).for_each(|(a, b)| *a = (*a + b) * std::f32::consts::FRAC_1_SQRT_2);
        };
        if !self.weights.contains_key(&part("skip")) {
            add(x);
        } else {
            let side = self.linear(x, &part("skip"));
            add(&if doubles { side.stretched((0..x.count()).map(|_| 2)) } else { side });
        }
        out
    }

    /// Pitch or loudness, at twice the step rate.
    fn contour(&self, x: &Rows, name: &str) -> Rows {
        let x = (0..3).fold(x.clone(), |x, i| self.residual(&x, &format!("{name}{i}")));
        let (weight, bias) = self.get(&format!("{name}.out")).split_at(x.width);
        linear(&x, weight, bias)
    }

    /// The outline of the sound, at twice the step rate.
    fn shape(&self, sounds: &Rows, pitch: &Rows, energy: &Rows) -> Rows {
        let half = |x: &Rows, name: &str| {
            let k = self.get(name);
            let at = |i: usize| x.data.get(i.wrapping_sub(1)).copied().unwrap_or(0.0);
            let data = (0..x.count() / 2).map(|t| k[0] * at(2 * t) + k[1] * at(2 * t + 1) + k[2] * at(2 * t + 2) + k[3]);
            Rows { width: 1, data: data.collect() }
        };
        let (pitch, energy) = (half(pitch, "f.half"), half(energy, "n.half"));
        let sketch = self.conv(sounds, "res");
        let first = self.residual(&Rows::beside(&[sounds, &pitch, &energy]), "enc");
        (0..4).fold(first, |x, i| self.residual(&Rows::beside(&[&x, &sketch, &pitch, &energy]), &format!("dec{i}")))
    }

    /// Shapes a buzz at the right pitch, plus breath, into speech.
    fn sound(&self, shape: &Rows, pitch: &[f32], breath: &[f32]) -> Vec<f32> {
        let mut x = self.conv(shape, "in");
        self.norm(&mut x, "hn0", 1e-5);
        for i in 0..4 {
            let part = |suffix: &str| format!("h{i}{suffix}");
            let mut y = convolve_each(&x, self.get(&part(".dw")), self.get(&part(".dw.b")));
            self.norm(&mut y, &part(""), 1e-5);
            let mut y = self.linear(&y, &part(".up"));
            gelu(&mut y);
            let y = self.linear(&y, &part(".down"));
            for (row, add) in x.each().zip(y.data.chunks_exact(y.width)) {
                row.iter_mut().zip(add).zip(self.get(&part(".g"))).for_each(|((a, b), g)| *a += b * g);
            }
        }
        self.norm(&mut x, "hn1", 1e-5);
        let mut wide = self.linear(&x, "wide");
        let mut fine = self.linear(&x, "fine");
        // Both filters need one more row than they have; the last one holds.
        wide.width /= 2;
        fine.width /= 4;
        for m in [&mut wide, &mut fine] {
            m.data.extend_from_within(m.data.len() - m.width..);
        }

        let source = Source::new(pitch, breath);
        let buzz = self.wide.analyse(&source.buzz);
        let breath_in: Vec<Rows> = source.breath.iter().map(|signal| self.wide.analyse(signal)).collect();
        let at = self.get("wide.at");
        let bins = at.len();
        let mut mixed = Rows::new(wide.count(), 2 * bins);
        let mut filter = vec![0.0f32; 8 * bins];
        for (t, out) in mixed.each().enumerate() {
            let (bands, bend) = wide.row(t).split_at(wide.width - 1);
            spread(bands, at, &mut filter);
            let f: [&[f32]; 8] = std::array::from_fn(|i| &filter[i * bins..][..bins]);
            let hertz = pitch[(t / 2).min(pitch.len() - 1)].max(60.0);
            let turn = std::f32::consts::TAU * 0.5 * tanh(bend[0]) * (RATE as f32 / 600.0) / hertz;
            let angles: Vec<f32> = (0..bins).map(|k| turn * k as f32).collect();
            let (sin, cos) = sin_cos(&angles);
            let (re, im) = out.split_at_mut(bins);
            let (buzz_re, buzz_im) = buzz.row(t).split_at(bins);
            let from: [(&[f32], &[f32]); 5] = std::array::from_fn(|i| breath_in[i].row(t).split_at(bins));
            for k in 0..bins {
                let size = (f[1][k] * f[1][k] + f[2][k] * f[2][k]).sqrt().max(1e-4);
                let (a, b, gain) = (f[1][k] / size, f[2][k] / size, exp(f[0][k].min(6.0)));
                let (pr, pi) = (gain * (a * cos[k] - b * sin[k]), gain * (a * sin[k] + b * cos[k]));
                let air = exp(f[3][k].min(6.0));
                let mix = |part: [f32; 5]| {
                    air * (part[0] + part[1] * f[4][k] + part[2] * f[5][k] + part[3] * f[6][k] + part[4] * f[7][k])
                };
                re[k] = buzz_re[k] * pr - buzz_im[k] * pi + mix(std::array::from_fn(|i| from[i].0[k]));
                im[k] = buzz_re[k] * pi + buzz_im[k] * pr + mix(std::array::from_fn(|i| from[i].1[k]));
            }
        }
        let mut samples = self.wide.synthesise(&mixed);

        // A second, faster filter on fresh breath sharpens consonants.
        let turned: Vec<f32> = breath.iter().rev().copied().collect();
        let mut crisp = self.fine.analyse(&turned);
        let at = self.get("fine.at");
        let mut gains = vec![0.0f32; at.len()];
        for (t, row) in crisp.each().enumerate() {
            spread(fine.row(t), at, &mut gains);
            gains.iter_mut().for_each(|g| *g = exp(g.min(6.0)));
            for half in row.chunks_exact_mut(at.len()) {
                half.iter_mut().zip(&gains).for_each(|(v, g)| *v *= g);
            }
        }
        samples.iter_mut().zip(self.fine.synthesise(&crisp)).for_each(|(a, b)| *a += b);
        samples
    }
}

/// Blends each group of bands out to every frequency.
fn spread(bands: &[f32], at: &[f32], out: &mut [f32]) {
    let size = bands.len() * at.len() / out.len();
    for (bands, out) in bands.chunks_exact(size).zip(out.chunks_exact_mut(at.len())) {
        for (out, at) in out.iter_mut().zip(at) {
            let low = (*at as usize).min(size - 2);
            *out = bands[low] + (bands[low + 1] - bands[low]) * (at - low as f32);
        }
    }
}

/// The raw material: a buzz of equal harmonics, and breath that pulses with it.
struct Source {
    buzz: Vec<f32>,
    breath: [Vec<f32>; 5],
}

impl Source {
    fn new(pitch: &[f32], breath: &[f32]) -> Self {
        let turns: Vec<f64> = pitch.iter().map(|hz| *hz as f64 * FRAME as f64 / RATE as f64).collect();
        let mut total = 0.0f64;
        let phase: Vec<f32> = turns.iter().map(|t| { total += t; (total - total.floor()) as f32 }).collect();
        let last = pitch.len() - 1;
        // Half a turn of the pitch at each sample, folded to stay near zero.
        let halves: Vec<f32> = (0..breath.len())
            .map(|n| {
                let at = (n as f32 + 0.5) / FRAME as f32 - 0.5;
                let i = at.floor().clamp(0.0, last as f32);
                let next = turns.get(i as usize + 1).copied().unwrap_or(0.0) as f32;
                let turn = phase[i as usize] + (at - i).clamp(0.0, 1.0) * next;
                (turn - turn.round_ties_even()) * std::f32::consts::PI
            })
            .collect();
        // Summing n equal harmonics has a closed form: sin(nx) sin((n+1)x) / sin(x).
        let harmonics: Vec<f32> = pitch
            .iter()
            .map(|hz| if *hz > 10.0 { ((11_000.0 / hz).ceil() - 1.0).min(HARMONICS) } else { 0.0 })
            .collect();
        let times = |plus: f32| -> Vec<f32> {
            halves.iter().enumerate().map(|(n, x)| x * (harmonics[n / FRAME] + plus)).collect()
        };
        let (low, _) = sin_cos(&times(0.0));
        let (high, _) = sin_cos(&times(1.0));
        let (sin, cos) = sin_cos(&halves);
        let buzz = low.iter().zip(&high).zip(&sin).map(|((a, b), s)| if s.abs() < 1e-6 { 0.0 } else { 0.1 * a * b / s });
        let pulse = |wave: &dyn Fn(f32, f32) -> f32| -> Vec<f32> {
            breath.iter().enumerate()
                .map(|(n, b)| if harmonics[n / FRAME] > 0.0 { b * wave(sin[n], cos[n]) } else { 0.0 })
                .collect()
        };
        // One and two pulses per turn, from half-angle identities.
        let once = |s: f32, c: f32| (2.0 * s * c, 1.0 - 2.0 * s * s);
        Self {
            buzz: buzz.collect(),
            breath: [
                breath.to_vec(),
                pulse(&|s, c| once(s, c).1),
                pulse(&|s, c| once(s, c).0),
                pulse(&|s, c| { let (s, c) = once(s, c); c * c - s * s }),
                pulse(&|s, c| { let (s, c) = once(s, c); 2.0 * s * c }),
            ],
        }
    }
}
