//! Sound out. A ring of samples is filled by the reader and emptied by macOS;
//! how far macOS has emptied it is the only thing we call "reading".

use crate::voice::RATE;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::time::Instant;

/// Ten seconds of speech.
pub const ROOM: usize = RATE * 10;

pub struct Queue {
    ring: Box<[AtomicU32]>,
    /// Samples ever written, and ever taken by the output.
    written: AtomicU64,
    taken: AtomicU64,
    /// Samples before this one are to be dropped.
    skip: AtomicU64,
    hold: AtomicBool,
    /// How often the output has asked for sound: proof that it is alive.
    asked: AtomicU64,
    level: AtomicU32,
    gain: AtomicU32,
    pub silent: bool,
    born: Instant,
    /// When sound was first really heard since `listen`, in microseconds.
    first: AtomicU64,
}

impl Queue {
    pub fn new(silent: bool) -> Self {
        Queue {
            ring: (0..ROOM).map(|_| AtomicU32::new(0)).collect(),
            written: AtomicU64::new(0),
            taken: AtomicU64::new(0),
            skip: AtomicU64::new(0),
            hold: AtomicBool::new(true),
            asked: AtomicU64::new(0),
            level: AtomicU32::new(0),
            gain: AtomicU32::new(0),
            silent,
            born: Instant::now(),
            first: AtomicU64::new(u64::MAX),
        }
    }
    /// Starts waiting for the next audible sample.
    pub fn listen(&self) {
        self.first.store(0, Release);
    }
    /// When the sound asked for by `listen` was handed to the Mac.
    pub fn heard_at(&self) -> Option<Instant> {
        let first = self.first.load(Acquire);
        (first != 0 && first != u64::MAX).then(|| self.born + std::time::Duration::from_micros(first))
    }
    /// Tidies up while no output is running.
    pub fn settle(&self) {
        self.taken.store(self.taken(), Release);
        self.gain.store(0, Release);
        self.level.store(0, Release);
    }
    pub fn written(&self) -> u64 {
        self.written.load(Acquire)
    }
    pub fn taken(&self) -> u64 {
        self.taken.load(Acquire).max(self.skip.load(Acquire))
    }
    pub fn asked(&self) -> u64 {
        self.asked.load(Relaxed)
    }
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Relaxed))
    }
    pub fn room(&self) -> usize {
        ROOM - (self.written() - self.taken.load(Acquire)) as usize
    }
    /// Only the reader's own thread may call this.
    pub fn write(&self, samples: &[f32]) -> usize {
        let at = self.written();
        let count = samples.len().min(self.room());
        for (i, v) in samples[..count].iter().enumerate() {
            self.ring[(at as usize + i) % ROOM].store(v.to_bits(), Relaxed);
        }
        self.written.store(at + count as u64, Release);
        count
    }
    pub fn hold(&self, on: bool) {
        self.hold.store(on, Release);
    }
    /// Drops everything written so far.
    pub fn clear(&self) {
        self.skip.store(self.written(), Release);
    }

    /// Fills `out` with the next samples. Runs on the system's sound thread:
    /// no locks, no memory, no waiting.
    pub fn fill(&self, out: &mut [f32]) {
        const RAMP: f32 = 1.0 / (RATE as f32 * 0.008);
        // 50 dB below the loudest sound there can be.
        const AUDIBLE: f32 = 0.003_162;
        self.asked.fetch_add(1, Relaxed);
        let written = self.written.load(Acquire);
        let skip = self.skip.load(Acquire);
        let mut taken = self.taken.load(Relaxed);
        let mut gain = f32::from_bits(self.gain.load(Relaxed));
        // New sound begins softly by itself; only going on after a pause needs the ramp.
        if taken == skip && !self.hold.load(Relaxed) {
            gain = 1.0;
        }
        let mut sum = 0.0;
        let mut loud = None;
        for (i, v) in out.iter_mut().enumerate() {
            // Dropped sound fades out first, so that stopping never clicks.
            let dropped = taken < skip;
            let target = if dropped || self.hold.load(Relaxed) { 0.0 } else { 1.0 };
            gain = if gain < target { (gain + RAMP).min(target) } else { (gain - RAMP).max(target) };
            if dropped && gain == 0.0 {
                taken = skip;
            }
            *v = 0.0;
            if taken < written && (gain > 0.0 || target > 0.0) {
                *v = f32::from_bits(self.ring[taken as usize % ROOM].load(Relaxed)) * gain;
                taken += 1;
            }
            sum += *v * *v;
            if loud.is_none() && v.abs() > AUDIBLE {
                loud = Some(i);
            }
        }
        if let Some(i) = loud
            && self.first.load(Relaxed) == 0
        {
            self.first.store(self.born.elapsed().as_micros() as u64 + (i * 1_000_000 / RATE) as u64 + 1, Release);
        }
        self.taken.store(taken, Release);
        self.gain.store(gain.to_bits(), Relaxed);
        self.level.store((sum / out.len().max(1) as f32).sqrt().to_bits(), Relaxed);
        if self.silent {
            out.fill(0.0);
        }
    }
}

/// Something that empties a queue at the pace of real sound.
pub trait Output: Send {
    fn start(&mut self, queue: &Arc<Queue>) -> Result<(), String>;
    fn stop(&mut self);
    /// Seconds between taking a sample and hearing it.
    fn delay(&self) -> f32 {
        0.0
    }
}

#[repr(C)]
struct Description {
    kind: u32,
    subkind: u32,
    maker: u32,
    flags: u32,
    mask: u32,
}
#[repr(C)]
struct Format {
    rate: f64,
    id: u32,
    flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}
#[repr(C)]
struct Buffer {
    channels: u32,
    size: u32,
    data: *mut f32,
}
#[repr(C)]
struct Buffers {
    count: u32,
    first: Buffer,
}
type Render = extern "C" fn(*mut c_void, *mut u32, *const c_void, u32, u32, *mut Buffers) -> i32;
#[repr(C)]
struct Callback {
    render: Render,
    context: *const c_void,
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioComponentFindNext(after: *mut c_void, description: *const Description) -> *mut c_void;
    fn AudioComponentInstanceNew(component: *mut c_void, unit: *mut *mut c_void) -> i32;
    fn AudioComponentInstanceDispose(unit: *mut c_void) -> i32;
    fn AudioUnitInitialize(unit: *mut c_void) -> i32;
    fn AudioUnitUninitialize(unit: *mut c_void) -> i32;
    fn AudioUnitSetProperty(unit: *mut c_void, id: u32, scope: u32, element: u32, data: *const c_void, size: u32) -> i32;
    fn AudioUnitGetProperty(unit: *mut c_void, id: u32, scope: u32, element: u32, data: *mut c_void, size: *mut u32) -> i32;
    fn AudioOutputUnitStart(unit: *mut c_void) -> i32;
    fn AudioOutputUnitStop(unit: *mut c_void) -> i32;
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(object: u32, address: *const [u32; 3], more: u32, extra: *const c_void, size: *mut u32, data: *mut c_void) -> i32;
}

const fn code(text: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*text)
}

extern "C" fn render(context: *mut c_void, _: *mut u32, _: *const c_void, _: u32, frames: u32, buffers: *mut Buffers) -> i32 {
    // SAFETY: `context` is the queue that `Speakers` keeps alive until the unit
    // is disposed, and macOS passes one mono buffer of `frames` samples.
    unsafe {
        let buffer = &(*buffers).first;
        if !buffer.data.is_null() {
            let count = (frames as usize).min(buffer.size as usize / 4);
            (*(context as *const Queue)).fill(std::slice::from_raw_parts_mut(buffer.data, count));
        }
    }
    0
}

/// Seconds between handing over a sample and hearing it.
unsafe fn delay(unit: *mut c_void) -> f32 {
    const LATENCY: u32 = code(b"ltnc");
    // SAFETY: every call writes at most `size` bytes into a value of that size.
    unsafe {
        let read = |id: u32| {
            let (mut value, mut size) = (0u32, 4u32);
            AudioUnitGetProperty(unit, id, 2, 0, (&raw mut value).cast(), &mut size);
            value
        };
        let seconds = |id: u32, scope: u32| {
            let (mut value, mut size) = (0f64, 8u32);
            AudioUnitGetProperty(unit, id, scope, 0, (&raw mut value).cast(), &mut size);
            value as f32
        };
        let (mut stream, mut size) = (0u32, 4u32);
        AudioObjectGetPropertyData(read(code(b"stm#")), &[LATENCY, code(b"glob"), 0], 0, null(), &mut size, (&raw mut stream).cast());
        let frames = stream + read(LATENCY) + read(code(b"fsiz")) + read(code(b"saft"));
        (frames as f32 / seconds(2, 2).max(8000.0) + seconds(12, 0)).min(0.5)
    }
}

/// The Mac's current sound output; macOS moves it when the user picks another.
#[derive(Default)]
pub struct Speakers {
    open: Option<(*mut c_void, Arc<Queue>)>,
    delay: f32,
}

// SAFETY: the unit is only touched through `&mut self`, by one thread at a time.
unsafe impl Send for Speakers {}

impl Output for Speakers {
    fn start(&mut self, queue: &Arc<Queue>) -> Result<(), String> {
        self.stop();
        let fail = |what: &str, code: i32| if code == 0 { Ok(()) } else { Err(format!("{what} ({code})")) };
        let description = Description { kind: code(b"auou"), subkind: code(b"def "), maker: code(b"appl"), flags: 0, mask: 0 };
        let format = Format {
            rate: RATE as f64,
            id: code(b"lpcm"),
            flags: 1 | 8, // floating point, packed
            bytes_per_packet: 4,
            frames_per_packet: 1,
            bytes_per_frame: 4,
            channels: 1,
            bits: 32,
            reserved: 0,
        };
        let callback = Callback { render, context: Arc::as_ptr(queue).cast() };
        let mut unit = null_mut();
        // SAFETY: plain calls into AudioToolbox with structures it copies. The
        // queue outlives the unit: `open` holds both and drops the unit first.
        unsafe {
            let component = AudioComponentFindNext(null_mut(), &description);
            if component.is_null() {
                return Err("no sound output".into());
            }
            fail("open", AudioComponentInstanceNew(component, &mut unit))?;
            self.open = Some((unit, queue.clone()));
            let set = |id, data: *const c_void, size| AudioUnitSetProperty(unit, id, 1, 0, data, size as u32);
            fail("format", set(8, (&raw const format).cast(), size_of::<Format>()))?;
            fail("callback", set(23, (&raw const callback).cast(), size_of::<Callback>()))?;
            // Ask for 128 samples at a time: with the usual 512 every reading starts
            // 12 ms later. An output that cannot do this keeps its own step.
            let step = 128u32;
            AudioUnitSetProperty(unit, code(b"fsiz"), 0, 0, (&raw const step).cast(), 4);
            fail("prepare", AudioUnitInitialize(unit))?;
            fail("start", AudioOutputUnitStart(unit))?;
            self.delay = delay(unit);
        }
        Ok(())
    }

    fn stop(&mut self) {
        if let Some((unit, queue)) = self.open.take() {
            // SAFETY: the unit was opened by `start` and is not used afterwards.
            unsafe {
                AudioOutputUnitStop(unit);
                AudioUnitUninitialize(unit);
                AudioComponentInstanceDispose(unit);
            }
            drop(queue);
        }
    }

    fn delay(&self) -> f32 {
        self.delay
    }
}

impl Drop for Speakers {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_comes_out_in_order_and_holding_loses_nothing() {
        let queue = Queue::new(false);
        let wave: Vec<f32> = (0..5000).map(|i| 0.1 + i as f32 / 1e5).collect();
        assert_eq!(queue.write(&wave), 5000);
        let mut out = vec![0.0; 512];
        queue.fill(&mut out);
        assert!(out.iter().all(|v| *v == 0.0) && queue.taken() == 0, "held sound must not move");
        queue.hold(false);
        queue.fill(&mut out);
        assert_eq!(out[500], wave[500]);
        queue.hold(true);
        queue.fill(&mut out);
        let paused = queue.taken();
        queue.fill(&mut out);
        assert_eq!(queue.taken(), paused);
        queue.hold(false);
        queue.fill(&mut out);
        assert_eq!(queue.taken(), paused + 512);
    }

    #[test]
    fn clearing_fades_out_and_then_plays_only_new_sound() {
        let queue = Queue::new(false);
        queue.write(&[0.5; 4000]);
        queue.hold(false);
        let mut out = vec![0.0; 400];
        queue.fill(&mut out);
        queue.clear();
        queue.write(&[-0.25; 4000]);
        let mut next = vec![0.0; 1000];
        queue.fill(&mut next);
        assert!(next[0] > 0.4, "no click");
        assert_eq!(next[999], -0.25);
        let jumps = next.windows(2).map(|w| (w[0] - w[1]).abs()).fold(0.0, f32::max);
        assert!(jumps < 0.02, "a jump of {jumps} would click");
        assert!((4750..4850).contains(&queue.taken()), "only the fade may delay new sound");
    }

    #[test]
    fn a_full_ring_takes_no_more_than_it_can_hold() {
        let queue = Queue::new(false);
        assert_eq!(queue.write(&vec![0.1; ROOM + 5]), ROOM);
        assert_eq!(queue.write(&[0.1]), 0);
    }
}
