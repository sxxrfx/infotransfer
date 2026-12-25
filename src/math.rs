//! The arithmetic the voice needs. Matrix products and sines run on Apple's Accelerate; the rest
//! are plain loops the compiler vectorises.
//!
//! Everything is time-major: one row per step, one column per channel.

use std::os::raw::c_int;

#[link(name = "Accelerate", kind = "framework")]
unsafe extern "C" {
    fn cblas_sgemm(
        order: c_int, ta: c_int, tb: c_int, m: c_int, n: c_int, k: c_int, alpha: f32,
        a: *const f32, lda: c_int, b: *const f32, ldb: c_int, beta: f32, c: *mut f32, ldc: c_int,
    );
    fn cblas_sgemv(
        order: c_int, trans: c_int, m: c_int, n: c_int, alpha: f32, a: *const f32, lda: c_int,
        x: *const f32, incx: c_int, beta: f32, y: *mut f32, incy: c_int,
    );
    fn vvsincosf(sin: *mut f32, cos: *mut f32, x: *const f32, n: *const c_int);
}
const ROWS: c_int = 101;
const PLAIN: c_int = 111;

/// `out += a · b`, where `a` is `m × k` and `b` is `k × n`.
pub fn add_product(a: &[f32], b: &[f32], out: &mut [f32], m: usize, k: usize, n: usize) {
    if m == 0 || k == 0 || n == 0 {
        return;
    }
    assert!(a.len() >= m * k && b.len() >= k * n && out.len() >= m * n);
    let (rows, inner, columns) = (m as c_int, k as c_int, n as c_int);
    // SAFETY: the assertion above covers every element the call reads or writes.
    unsafe {
        cblas_sgemm(
            ROWS, PLAIN, PLAIN, rows, columns, inner, 1.0, a.as_ptr(), inner, b.as_ptr(), columns,
            1.0, out.as_mut_ptr(), columns,
        );
    }
}

/// `out += a · x`, where `a` is `m × n`.
fn add_row_product(a: &[f32], x: &[f32], out: &mut [f32]) {
    let (m, n) = (out.len(), x.len());
    assert!(a.len() >= m * n);
    // SAFETY: the assertion above covers every element the call reads or writes.
    unsafe {
        cblas_sgemv(
            ROWS, PLAIN, m as c_int, n as c_int, 1.0, a.as_ptr(), n as c_int, x.as_ptr(), 1, 1.0,
            out.as_mut_ptr(), 1,
        );
    }
}

pub fn sin_cos(x: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut sin, mut cos) = (vec![0.0; x.len()], vec![0.0; x.len()]);
    let count = x.len() as c_int;
    // SAFETY: all three buffers hold `count` values.
    unsafe { vvsincosf(sin.as_mut_ptr(), cos.as_mut_ptr(), x.as_ptr(), &count) };
    (sin, cos)
}

#[derive(Clone, Default)]
pub struct Rows {
    pub width: usize,
    pub data: Vec<f32>,
}

impl Rows {
    pub fn new(count: usize, width: usize) -> Self {
        Self { width, data: vec![0.0; count * width] }
    }
    pub fn count(&self) -> usize {
        self.data.len() / self.width
    }
    pub fn row(&self, i: usize) -> &[f32] {
        &self.data[i * self.width..][..self.width]
    }
    pub fn each(&mut self) -> std::slice::ChunksExactMut<'_, f32> {
        self.data.chunks_exact_mut(self.width)
    }
    /// Puts matrices side by side.
    pub fn beside(parts: &[&Rows]) -> Rows {
        let count = parts[0].count();
        let mut data = Vec::with_capacity(count * parts.iter().map(|p| p.width).sum::<usize>());
        for i in 0..count {
            parts.iter().for_each(|part| data.extend_from_slice(part.row(i)));
        }
        Rows { width: data.len() / count, data }
    }
    /// Repeats row `i` `times[i]` times.
    pub fn stretched(&self, times: impl Iterator<Item = usize>) -> Rows {
        let mut data = Vec::new();
        for (i, count) in times.enumerate() {
            (0..count).for_each(|_| data.extend_from_slice(self.row(i)));
        }
        Rows { width: self.width, data }
    }
}

pub fn linear(x: &Rows, weight: &[f32], bias: &[f32]) -> Rows {
    let width = weight.len() / x.width;
    let mut out = Rows::new(x.count(), width);
    if !bias.is_empty() {
        out.each().for_each(|row| row.copy_from_slice(bias));
    }
    add_product(&x.data, weight, &mut out.data, x.count(), x.width, width);
    out
}

/// A centred convolution over time; `weight` is `kernel × in × out`.
pub fn convolve(x: &Rows, weight: &[f32], bias: &[f32], kernel: usize) -> Rows {
    if kernel == 1 {
        return linear(x, weight, bias);
    }
    let (count, step) = (x.count(), weight.len() / kernel);
    let width = step / x.width;
    let mut out = Rows::new(count, width);
    out.each().for_each(|row| row.copy_from_slice(bias));
    for (k, weight) in weight.chunks_exact(step).enumerate() {
        // Row t of the output reads row t + shift of the input.
        let shift = k as isize - (kernel / 2) as isize;
        let (from, to) = (shift.max(0) as usize, (-shift).max(0) as usize);
        let overlap = count.saturating_sub(shift.unsigned_abs());
        add_product(
            &x.data[(from * x.width).min(x.data.len())..], weight,
            &mut out.data[(to * width).min(count * width)..], overlap, x.width, width,
        );
    }
    out
}

/// A convolution that keeps channels apart; `weight` is `kernel × channels`.
pub fn convolve_each(x: &Rows, weight: &[f32], bias: &[f32]) -> Rows {
    let (count, width) = (x.count(), x.width);
    let kernel = weight.len() / width;
    let mut out = Rows::new(count, width);
    for (t, row) in out.each().enumerate() {
        row.copy_from_slice(bias);
        for (k, weight) in weight.chunks_exact(width).enumerate() {
            if let Some(source) = (t + k).checked_sub(kernel / 2).filter(|s| *s < count) {
                row.iter_mut().zip(weight).zip(x.row(source)).for_each(|((o, w), x)| *o += w * x);
            }
        }
    }
    out
}

/// Doubles the length with a learned 3-step kernel per channel.
pub fn unpool(x: &Rows, weight: &[f32], bias: &[f32]) -> Rows {
    let (count, width) = (x.count(), x.width);
    let mut out = Rows::new(count * 2, width);
    out.each().for_each(|row| row.copy_from_slice(bias));
    for t in 0..count {
        for (k, weight) in weight.chunks_exact(width).enumerate() {
            if let Some(target) = (2 * t + k).checked_sub(1).filter(|s| *s < 2 * count) {
                let row = &mut out.data[target * width..][..width];
                row.iter_mut().zip(weight).zip(x.row(t)).for_each(|((o, w), x)| *o += w * x);
            }
        }
    }
    out
}

/// Normalises each row, then scales and shifts each channel.
pub fn norm_rows(x: &mut Rows, scale: &[f32], shift: &[f32], epsilon: f32) {
    let size = x.width as f32;
    for row in x.each() {
        let mean = sum(row) / size;
        row.iter_mut().for_each(|v| *v -= mean);
        let inverse = 1.0 / (sum_of_squares(row) / size + epsilon).sqrt();
        row.iter_mut().zip(scale).zip(shift).for_each(|((v, s), t)| *v = *v * inverse * s + t);
    }
}

/// Normalises each channel over time, then scales and shifts it.
pub fn norm_channels(x: &Rows, scale: &[f32], shift: &[f32]) -> Rows {
    let (count, width) = (x.count() as f32, x.width);
    let (mut mean, mut spread) = (vec![0.0f32; width], vec![0.0f32; width]);
    for row in x.data.chunks_exact(width) {
        mean.iter_mut().zip(row).for_each(|(m, v)| *m += v);
    }
    mean.iter_mut().for_each(|m| *m /= count);
    for row in x.data.chunks_exact(width) {
        spread.iter_mut().zip(row).zip(&mean).for_each(|((s, v), m)| *s += (v - m) * (v - m));
    }
    let gain: Vec<f32> = spread.iter().zip(scale).map(|(s, k)| k / (s / count + 1e-5).sqrt()).collect();
    let offset: Vec<f32> = mean.iter().zip(&gain).zip(shift).map(|((m, g), t)| t - m * g).collect();
    let mut out = x.clone();
    for row in out.each() {
        row.iter_mut().zip(&gain).zip(&offset).for_each(|((v, g), o)| *v = *v * g + o);
    }
    out
}

fn sum(x: &[f32]) -> f32 {
    let (blocks, rest) = x.as_chunks::<16>();
    let mut lanes = [0.0f32; 16];
    blocks.iter().for_each(|b| lanes.iter_mut().zip(b).for_each(|(l, v)| *l += v));
    lanes.iter().chain(rest).sum()
}
fn sum_of_squares(x: &[f32]) -> f32 {
    let (blocks, rest) = x.as_chunks::<16>();
    let mut lanes = [0.0f32; 16];
    blocks.iter().for_each(|b| lanes.iter_mut().zip(b).for_each(|(l, v)| *l += v * v));
    lanes.iter().sum::<f32>() + rest.iter().map(|v| v * v).sum::<f32>()
}

/// e^x to about 1e-7, in a form that vectorises.
#[inline(always)]
pub fn exp(x: f32) -> f32 {
    let x = x.clamp(-87.0, 88.0);
    let n = (x * std::f32::consts::LOG2_E).round_ties_even();
    let r = (x - n * 0.693_359_4) + n * 2.121_944_4e-4;
    let p = 1.0
        + r * (1.0 + r * (0.5 + r * (0.166_666_66 + r * (0.041_666_4 + r * (0.008_333_7 + r * 0.001_398_2)))));
    p * f32::from_bits(((n as i32 + 127) << 23) as u32)
}
#[inline(always)]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + exp(-x))
}
#[inline(always)]
pub fn tanh(x: f32) -> f32 {
    1.0 - 2.0 / (1.0 + exp(2.0 * x))
}
/// The usual five-term fit (Abramowitz and Stegun 7.1.26), good to 1.5e-7.
#[inline(always)]
fn erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let p = t * (0.254_829_6 + t * (-0.284_496_72 + t * (1.421_413_8 + t * (-1.453_152 + t * 1.061_405_4))));
    (1.0 - p * exp(-x * x)).copysign(x)
}
pub fn gelu(x: &mut Rows) {
    x.data.iter_mut().for_each(|v| *v *= 0.5 * (1.0 + erf(*v * std::f32::consts::FRAC_1_SQRT_2)));
}
/// The cheaper GELU that the text layers were trained with.
pub fn gelu_tanh(x: &mut Rows) {
    x.data.iter_mut().for_each(|v| *v *= 0.5 * (1.0 + tanh(0.797_884_6 * (*v + 0.044_715 * *v * *v * *v))));
}
pub fn leaky(x: &mut Rows) {
    x.data.iter_mut().for_each(|v| *v = if *v < 0.0 { *v * 0.2 } else { *v });
}
pub fn softmax(row: &mut [f32]) {
    let top = row.iter().fold(f32::MIN, |a, b| a.max(*b));
    row.iter_mut().for_each(|v| *v = exp(*v - top));
    let scale = 1.0 / sum(row);
    row.iter_mut().for_each(|v| *v *= scale);
}

/// One direction of an LSTM. Gate order is input, output, forget, cell.
pub fn lstm(x: &Rows, input: &[f32], recurrent: &[f32], bias: &[f32], backward: bool) -> Rows {
    let size = bias.len() / 4;
    let gates = linear(x, input, bias);
    let mut out = Rows::new(x.count(), size);
    let (mut hidden, mut cell, mut gate) = (vec![0.0f32; size], vec![0.0f32; size], vec![0.0f32; 4 * size]);
    for step in 0..x.count() {
        let t = if backward { x.count() - 1 - step } else { step };
        gate.copy_from_slice(gates.row(t));
        add_row_product(recurrent, &hidden, &mut gate);
        let (open, fresh) = gate.split_at_mut(3 * size);
        open.iter_mut().for_each(|v| *v = sigmoid(*v));
        fresh.iter_mut().for_each(|v| *v = tanh(*v));
        let (enter, rest) = open.split_at(size);
        let (leave, forget) = rest.split_at(size);
        for i in 0..size {
            cell[i] = forget[i] * cell[i] + enter[i] * fresh[i];
            hidden[i] = leave[i] * tanh(cell[i]);
        }
        out.data[t * size..][..size].copy_from_slice(&hidden);
    }
    out
}

/// Short-time Fourier transform with a Hann window and a hop of half or a quarter window.
/// At these sizes a plain matrix product beats a general FFT on Apple's matrix units.
pub struct Spectrum {
    size: usize,
    hop: usize,
    forward: Vec<f32>,
    back: Vec<f32>,
    window: Vec<f32>,
}

impl Spectrum {
    pub fn new(size: usize, hop: usize) -> Self {
        let bins = size / 2 + 1;
        let turn = std::f64::consts::TAU / size as f64;
        let window: Vec<f32> = (0..size).map(|n| (0.5 - 0.5 * (turn * n as f64).cos()) as f32).collect();
        let (mut forward, mut back) = (vec![0.0; size * 2 * bins], vec![0.0; size * 2 * bins]);
        for n in 0..size {
            for k in 0..bins {
                let (sin, cos) = (turn * (n * k % size) as f64).sin_cos();
                let twice = if k == 0 || k == size / 2 { 1.0 } else { 2.0 };
                let gain = twice * window[n] / size as f32;
                forward[n * 2 * bins + k] = window[n] * cos as f32;
                forward[n * 2 * bins + bins + k] = -window[n] * sin as f32;
                back[k * size + n] = gain * cos as f32;
                back[(bins + k) * size + n] = -gain * sin as f32;
            }
        }
        Self { size, hop, forward, back, window }
    }
    /// One row per hop: real parts, then imaginary parts. The ends are mirrored.
    pub fn analyse(&self, signal: &[f32]) -> Rows {
        let (half, last) = (self.size / 2, signal.len() - 1);
        let mirrored: Vec<f32> = (0..half)
            .map(|i| signal[half - i])
            .chain(signal.iter().copied())
            .chain((0..half).map(|i| signal[last - 1 - i]))
            .collect();
        let count = signal.len() / self.hop + 1;
        let mut frames = Rows::new(count, self.size);
        for (i, row) in frames.each().enumerate() {
            row.copy_from_slice(&mirrored[i * self.hop..][..self.size]);
        }
        linear(&frames, &self.forward, &[])
    }
    pub fn synthesise(&self, spectrum: &Rows) -> Vec<f32> {
        let frames = linear(spectrum, &self.back, &[]);
        let length = (frames.count() - 1) * self.hop + self.size;
        let (mut signal, mut weight) = (vec![0.0f32; length], vec![0.0f32; length]);
        for i in 0..frames.count() {
            let at = i * self.hop..i * self.hop + self.size;
            signal[at.clone()].iter_mut().zip(frames.row(i)).for_each(|(s, v)| *s += v);
            weight[at].iter_mut().zip(&self.window).for_each(|(s, w)| *s += w * w);
        }
        let inside = self.size / 2..length - self.size / 2;
        signal[inside.clone()].iter().zip(&weight[inside]).map(|(s, w)| s / w.max(1e-8)).collect()
    }
}
