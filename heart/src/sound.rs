//! Shapes the voice for long listening: no rumble, less hiss, soft edges.

use crate::voice::RATE;
use std::f32::consts::TAU;

/// One second-order filter; formulas from the public Audio EQ Cookbook.
#[derive(Clone)]
struct Filter {
    b: [f32; 3],
    a: [f32; 2],
    kept: [f32; 2],
}

enum Shape {
    LowCut,
    HighCut,
    HighShelf(f32),
    Peak(f32),
}

impl Filter {
    fn new(shape: Shape, hz: f32, q: f32) -> Self {
        let (sin, cos) = (TAU * hz / RATE as f32).sin_cos();
        let alpha = sin / (2.0 * q);
        let gain = |db: f32| 10f32.powf(db / 40.0);
        let (b, a) = match shape {
            Shape::LowCut => ([(1.0 + cos) / 2.0, -1.0 - cos, (1.0 + cos) / 2.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha]),
            Shape::HighCut => ([(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha]),
            Shape::Peak(db) => {
                let g = gain(db);
                ([1.0 + alpha * g, -2.0 * cos, 1.0 - alpha * g], [1.0 + alpha / g, -2.0 * cos, 1.0 - alpha / g])
            }
            Shape::HighShelf(db) => {
                let g = gain(db);
                let root = 2.0 * g.sqrt() * alpha;
                (
                    [g * (g + 1.0 + (g - 1.0) * cos + root), -2.0 * g * (g - 1.0 + (g + 1.0) * cos), g * (g + 1.0 + (g - 1.0) * cos - root)],
                    [g + 1.0 - (g - 1.0) * cos + root, 2.0 * (g - 1.0 - (g + 1.0) * cos), g + 1.0 - (g - 1.0) * cos - root],
                )
            }
        };
        Filter { b: b.map(|v| v / a[0]), a: [a[1] / a[0], a[2] / a[0]], kept: [0.0; 2] }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.kept[0];
        self.kept = [self.b[1] * x - self.a[0] * y + self.kept[1], self.b[2] * x - self.a[1] * y];
        y
    }
}

pub struct Tone {
    chain: Vec<Filter>,
    hiss: Filter,
    hiss_level: f32,
    level: f32,
}

impl Tone {
    pub fn new(softer: bool) -> Self {
        let mut chain = vec![
            Filter::new(Shape::LowCut, 70.0, 0.7),
            Filter::new(Shape::HighShelf(-3.0), 7500.0, 0.7),
            Filter::new(Shape::HighCut, 11_000.0, 0.7),
        ];
        if softer {
            chain.push(Filter::new(Shape::Peak(-3.0), 4500.0, 0.5));
        }
        Tone { chain, hiss: Filter::new(Shape::LowCut, 5000.0, 0.7), hiss_level: 0.0, level: 0.0 }
    }

    pub fn shape(&mut self, samples: &mut [f32]) {
        for v in samples.iter_mut() {
            let x = self.chain.iter_mut().fold(*v, |x, f| f.run(x));
            // An "s" is almost all hiss; turn only that part down, by at most half.
            let hiss = self.hiss.run(x);
            self.hiss_level += (hiss.abs() - self.hiss_level) * 0.01;
            self.level += (x.abs() - self.level) * 0.01;
            let share = self.hiss_level / (self.level + 1e-4);
            let cut = ((share - 0.5) * 1.5).clamp(0.0, 0.5);
            *v = (x - hiss * cut).clamp(-0.98, 0.98);
        }
    }
}

/// Where sound starts and stops, leaving out the quiet around it.
pub fn audible(samples: &[f32]) -> Option<(usize, usize)> {
    const WINDOW: usize = RATE / 200;
    let loud = |w: &[f32]| w.iter().map(|v| v * v).sum::<f32>() / w.len() as f32 > 0.004 * 0.004;
    let first = samples.chunks(WINDOW).position(loud)? * WINDOW;
    let last = samples.chunks(WINDOW).rposition(loud)?;
    // Every moment counts at the start, so the quiet part of that window goes too.
    let quiet = samples[first..].iter().position(|v| v.abs() > 0.004).unwrap_or(0);
    Some((first + quiet, ((last + 1) * WINDOW).min(samples.len())))
}

/// Without this a piece of speech would begin and end with a click.
pub fn fade_edges(samples: &mut [f32]) {
    let half = samples.len() / 2;
    let (start, end) = ((RATE / 1000).min(half), (RATE / 200).min(half));
    let fade = |i: usize, count: usize| i as f32 / count as f32;
    samples[..start].iter_mut().enumerate().for_each(|(i, v)| *v *= fade(i, start));
    samples.iter_mut().rev().take(end).enumerate().for_each(|(i, v)| *v *= fade(i, end));
}

/// Quiet random breath, the same every time for the same reading.
pub struct Breath(pub u64);

impl Breath {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32 + 0.5) / (1u64 << 24) as f32
    }
    pub fn fill(&mut self, out: &mut [f32]) {
        for pair in out.chunks_mut(2) {
            let (radius, turn) = ((-2.0 * self.unit().ln()).sqrt(), TAU * self.unit());
            let (sin, cos) = turn.sin_cos();
            pair.iter_mut().zip([cos, sin]).for_each(|(v, part)| *v = radius * part);
        }
    }
}
