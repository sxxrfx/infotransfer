//! Sound out. A ring of samples is filled by the reader and emptied by macOS;
//! how far macOS has emptied it is the only thing we call "reading".

use crate::voice::RATE;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::time::{Duration, Instant};

/// Ten seconds of speech.
pub const ROOM: usize = RATE * 10;

/// How many samples on each side make up the one between two others.
const REACH: usize = 16;
const RING: usize = ROOM + 4 * REACH;

pub struct Queue {
    ring: Box<[AtomicU32]>,
    /// Samples ever written, and ever taken by the output.
    written: AtomicU64,
    taken: AtomicU64,
    /// Samples before this one are to be dropped.
    skip: AtomicU64,
    /// With twice the samples: the next one lies between two of ours.
    between: AtomicBool,
    weights: [f32; REACH],
    hold: AtomicBool,
    /// How often the output has asked for sound: proof that it is alive.
    asked: AtomicU64,
    level: AtomicU32,
    gain: AtomicU32,
    pub silent: bool,
    born: Instant,
    /// When sound was first taken since `listen`, in microseconds, and how
    /// many microseconds later it reaches the output.
    first: AtomicU64,
    ahead: AtomicU64,
}

/// What the output asks for: one of our samples for each of its own, or for
/// every second one, and how long from now it plays the first of them.
#[derive(Clone, Copy, Default)]
pub struct Wish {
    pub twice: bool,
    pub ahead: Duration,
}

/// The first sound of a reading.
#[derive(Clone, Copy)]
pub struct First {
    /// When it was handed to the Mac.
    pub at: Instant,
    /// How much later it reaches the output.
    pub ahead: Duration,
}

impl Queue {
    pub fn new(silent: bool) -> Self {
        // Pages that nobody has written to cost no memory.
        let ring = Box::into_raw(vec![0u32; RING].into_boxed_slice());
        Queue {
            // SAFETY: an `AtomicU32` is laid out like a `u32`.
            ring: unsafe { Box::from_raw(ring as *mut [AtomicU32]) },
            written: AtomicU64::new(0),
            taken: AtomicU64::new(0),
            skip: AtomicU64::new(0),
            between: AtomicBool::new(false),
            weights: weights(),
            hold: AtomicBool::new(true),
            asked: AtomicU64::new(0),
            level: AtomicU32::new(0),
            gain: AtomicU32::new(0),
            silent,
            born: Instant::now(),
            first: AtomicU64::new(u64::MAX),
            ahead: AtomicU64::new(0),
        }
    }
    /// Starts waiting for the next audible sample.
    pub fn listen(&self) {
        self.first.store(0, Release);
    }
    /// The sound asked for by `listen`, once it has been taken.
    pub fn first(&self) -> Option<First> {
        let first = self.first.load(Acquire);
        let time = Duration::from_micros;
        (first != 0 && first != u64::MAX).then(|| First { at: self.born + time(first), ahead: time(self.ahead.load(Acquire)) })
    }
    /// Tidies up while no output is running.
    pub fn settle(&self) {
        self.taken.store(self.taken(), Release);
        self.gain.store(0, Release);
        self.level.store(0, Release);
        self.between.store(false, Release);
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
            self.ring[(at as usize + i) % RING].store(v.to_bits(), Relaxed);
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
    pub fn fill(&self, out: &mut [f32], wish: Wish) {
        const RAMP: f32 = 1.0 / (RATE as f32 * 0.008);
        // 50 dB below the loudest sound there can be.
        const AUDIBLE: f32 = 0.003_162;
        self.asked.fetch_add(1, Relaxed);
        let written = self.written.load(Acquire);
        let skip = self.skip.load(Acquire);
        let mut taken = self.taken.load(Relaxed);
        let mut gain = f32::from_bits(self.gain.load(Relaxed));
        let mut between = wish.twice && self.between.load(Relaxed);
        let ramp = if wish.twice { RAMP / 2.0 } else { RAMP };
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
            gain = if gain < target { (gain + ramp).min(target) } else { (gain - ramp).max(target) };
            if dropped && gain == 0.0 {
                (taken, between) = (skip, false);
            }
            *v = 0.0;
            if taken < written && (gain > 0.0 || target > 0.0) {
                let known = if taken < skip { 0 } else { skip }..written;
                let sample = |at: u64| if known.contains(&at) { f32::from_bits(self.ring[at as usize % RING].load(Relaxed)) } else { 0.0 };
                *v = gain
                    * if between {
                        let sides = |k: usize| taken.checked_sub(k as u64).map_or(0.0, sample) + sample(taken + 1 + k as u64);
                        self.weights.iter().enumerate().map(|(k, weight)| weight * sides(k)).sum::<f32>()
                    } else {
                        sample(taken)
                    };
                taken += u64::from(between || !wish.twice);
                between = wish.twice && !between;
            }
            sum += *v * *v;
            if loud.is_none() && v.abs() > AUDIBLE {
                loud = Some(i);
            }
        }
        if let Some(i) = loud
            && self.first.load(Relaxed) == 0
        {
            let rate = if wish.twice { RATE * 2 } else { RATE };
            self.ahead.store(wish.ahead.as_micros() as u64 + (i * 1_000_000 / rate) as u64, Relaxed);
            self.first.store(self.born.elapsed().as_micros() as u64 + 1, Release);
        }
        self.taken.store(taken, Release);
        self.between.store(between, Relaxed);
        self.gain.store(gain.to_bits(), Relaxed);
        self.level.store((sum / out.len().max(1) as f32).sqrt().to_bits(), Relaxed);
        if self.silent {
            out.fill(0.0);
        }
    }
}

/// How much each pair of neighbours counts for the sample in their middle.
/// macOS can do this too, but only hands over sound that is 0.7 ms older.
fn weights() -> [f32; REACH] {
    let raw: [f32; REACH] = std::array::from_fn(|k| {
        let (at, edge) = (k as f32 + 0.5, REACH as f32);
        let turn = std::f32::consts::PI * at;
        // Blackman's window, so that what is left over stays below hearing.
        let window = 0.42 + 0.5 * (turn / edge).cos() + 0.08 * (2.0 * turn / edge).cos();
        turn.sin() / turn * window
    });
    let sum: f32 = raw.iter().sum();
    raw.map(|v| v / sum / 2.0)
}

/// Something that empties a queue at the pace of real sound.
pub trait Output: Send {
    /// Done once beforehand: what takes long only the first time.
    fn warm(&mut self) {}
    fn start(&mut self, queue: &Arc<Queue>) -> Result<(), String>;
    fn stop(&mut self);
    /// How long after a sample has reached the output it is heard.
    fn delay(&self) -> Duration {
        Duration::ZERO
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
type Render = extern "C" fn(*mut c_void, *mut u32, *const Moment, u32, u32, *mut Buffers) -> i32;
#[repr(C)]
struct Callback {
    render: Render,
    context: *const c_void,
}
/// The start of an `AudioTimeStamp`.
#[repr(C)]
struct Moment {
    sample: f64,
    host: u64,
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

unsafe extern "C" {
    fn mach_absolute_time() -> u64;
    fn mach_timebase_info(info: *mut [u32; 2]) -> i32;
}

const fn code(text: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*text)
}

/// What the sound thread needs to know.
struct Feed {
    queue: Arc<Queue>,
    twice: bool,
    /// Nanoseconds in a tick of the Mac's clock.
    tick: f64,
}

extern "C" fn render(context: *mut c_void, _: *mut u32, moment: *const Moment, _: u32, frames: u32, buffers: *mut Buffers) -> i32 {
    // SAFETY: `context` is the feed that `Speakers` keeps alive until the unit
    // is disposed, and macOS passes one mono buffer of `frames` samples.
    unsafe {
        let (feed, buffer) = (&*(context as *const Feed), &(*buffers).first);
        if !buffer.data.is_null() {
            let count = (frames as usize).min(buffer.size as usize / 4);
            let ahead = (*moment).host.saturating_sub(mach_absolute_time()) as f64 * feed.tick;
            let wish = Wish { twice: feed.twice, ahead: Duration::from_nanos(ahead as u64) };
            feed.queue.fill(std::slice::from_raw_parts_mut(buffer.data, count), wish);
        }
    }
    0
}

/// SAFETY: `T` must be the type of this property.
unsafe fn property<T: Default>(unit: *mut c_void, id: u32, scope: u32) -> T {
    let (mut value, mut size) = (T::default(), size_of::<T>() as u32);
    // SAFETY: the call writes at most `size` bytes.
    unsafe { AudioUnitGetProperty(unit, id, scope, 0, (&raw mut value).cast(), &mut size) };
    value
}

/// SAFETY: `T` must be the type of this property.
unsafe fn about<T: Copy + Default, const N: usize>(object: u32, id: &[u8; 4], scope: &[u8; 4]) -> ([T; N], usize) {
    let (mut values, mut size) = ([T::default(); N], (N * size_of::<T>()) as u32);
    // SAFETY: the call writes at most `size` bytes.
    let problem = unsafe { AudioObjectGetPropertyData(object, &[code(id), code(scope), 0], 0, null(), &mut size, (&raw mut values).cast()) };
    (values, if problem == 0 { size as usize / size_of::<T>() } else { 0 })
}

/// The Mac's own speakers, whatever output is chosen. Only for measuring.
fn own_speakers() -> Option<u32> {
    std::env::var_os("INFOTRANSFER_OWN_SPEAKERS")?;
    // SAFETY: all of these are lists of 32-bit numbers.
    unsafe {
        let (all, count) = about::<u32, 32>(1, b"dev#", b"glob");
        all[..count].iter().copied().find(|device| {
            let built_in = about::<u32, 1>(*device, b"tran", b"glob").0[0] == code(b"bltn");
            built_in && about::<u32, 8>(*device, b"stm#", b"outp").1 > 0
        })
    }
}

/// SAFETY: the unit must be disposed of.
unsafe fn open_unit(kind: &[u8; 4]) -> Result<*mut c_void, i32> {
    let description = Description { kind: code(b"auou"), subkind: code(kind), maker: code(b"appl"), flags: 0, mask: 0 };
    let mut unit = null_mut();
    // SAFETY: both calls get valid pointers, and a missing component is not opened.
    unsafe {
        let component = AudioComponentFindNext(null_mut(), &description);
        let problem = if component.is_null() { -1 } else { AudioComponentInstanceNew(component, &mut unit) };
        if problem == 0 { Ok(unit) } else { Err(problem) }
    }
}

/// The Mac's current sound output; macOS moves it when the user picks another.
#[derive(Default)]
pub struct Speakers {
    open: Option<(*mut c_void, Box<Feed>)>,
    delay: Duration,
}

// SAFETY: the unit is only touched through `&mut self`, by one thread at a time.
unsafe impl Send for Speakers {}

impl Output for Speakers {
    /// The first unit takes 140 ms, the next ones 6.
    fn warm(&mut self) {
        // SAFETY: the unit is disposed of at once.
        unsafe {
            if let Ok(unit) = open_unit(b"def ") {
                AudioComponentInstanceDispose(unit);
            }
        }
    }

    fn start(&mut self, queue: &Arc<Queue>) -> Result<(), String> {
        self.stop();
        let fail = |what: &str, code: i32| if code == 0 { Ok(()) } else { Err(format!("{what} ({code})")) };
        let own = own_speakers();
        // SAFETY: plain calls into AudioToolbox with structures it copies. The
        // feed outlives the unit: `open` holds both and drops the unit first.
        unsafe {
            let unit = open_unit(if own.is_some() { b"ahal" } else { b"def " }).map_err(|problem| format!("open ({problem})"))?;
            let mut tick = [1; 2];
            mach_timebase_info(&mut tick);
            let feed = self.open.insert((unit, Box::new(Feed { queue: queue.clone(), twice: false, tick: tick[0] as f64 / tick[1] as f64 })));
            let set = |id, scope, data: *const c_void, size: usize| AudioUnitSetProperty(unit, id, scope, 0, data, size as u32);
            if let Some(device) = own {
                fail("speakers", set(2000, 0, (&raw const device).cast(), 4))?;
            }
            let rate = property::<f64>(unit, 2, 2);
            feed.1.twice = rate == RATE as f64 * 2.0;
            let format = Format {
                rate: if feed.1.twice { rate } else { RATE as f64 },
                id: code(b"lpcm"),
                flags: 1 | 8, // floating point, packed
                bytes_per_packet: 4,
                frames_per_packet: 1,
                bytes_per_frame: 4,
                channels: 1,
                bits: 32,
                reserved: 0,
            };
            fail("format", set(8, 1, (&raw const format).cast(), size_of::<Format>()))?;
            let callback = Callback { render, context: (&raw const *feed.1).cast() };
            fail("callback", set(23, 1, (&raw const callback).cast(), size_of::<Callback>()))?;
            // With the usual 512 samples at a time every reading starts 21 ms
            // later. An output that cannot do this keeps its own step.
            let step = 16u32;
            set(code(b"fsiz"), 0, (&raw const step).cast(), 4);
            fail("prepare", AudioUnitInitialize(unit))?;
            fail("start", AudioOutputUnitStart(unit))?;
            let stream = about::<u32, 1>(property(unit, code(b"stm#"), 2), b"ltnc", b"glob").0[0];
            let frames = stream + property::<u32>(unit, code(b"ltnc"), 2);
            self.delay = Duration::from_secs_f64((frames as f64 / rate.max(8000.0)).min(0.5));
        }
        Ok(())
    }

    fn stop(&mut self) {
        if let Some((unit, feed)) = self.open.take() {
            // SAFETY: the unit was opened by `start` and is not used afterwards.
            unsafe {
                AudioOutputUnitStop(unit);
                AudioUnitUninitialize(unit);
                AudioComponentInstanceDispose(unit);
            }
            drop(feed);
        }
    }

    fn delay(&self) -> Duration {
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
        queue.fill(&mut out, Wish::default());
        assert!(out.iter().all(|v| *v == 0.0) && queue.taken() == 0, "held sound must not move");
        queue.hold(false);
        queue.fill(&mut out, Wish::default());
        assert_eq!(out[500], wave[500]);
        queue.hold(true);
        queue.fill(&mut out, Wish::default());
        let paused = queue.taken();
        queue.fill(&mut out, Wish::default());
        assert_eq!(queue.taken(), paused);
        queue.hold(false);
        queue.fill(&mut out, Wish::default());
        assert_eq!(queue.taken(), paused + 512);
    }

    #[test]
    fn clearing_fades_out_and_then_plays_only_new_sound() {
        let queue = Queue::new(false);
        queue.write(&[0.5; 4000]);
        queue.hold(false);
        let mut out = vec![0.0; 400];
        queue.fill(&mut out, Wish::default());
        queue.clear();
        queue.write(&[-0.25; 4000]);
        let mut next = vec![0.0; 1000];
        queue.fill(&mut next, Wish::default());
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

    #[test]
    fn twice_the_samples_make_the_same_sound() {
        let wave = |hz: f64, at: f64| (0.25 * (std::f64::consts::TAU * hz * at).sin()) as f32;
        for hz in [200.0, 3000.0, 9000.0] {
            let queue = Queue::new(false);
            let sound: Vec<f32> = (0..4000).map(|i| wave(hz, i as f64 / RATE as f64)).collect();
            queue.write(&sound);
            queue.hold(false);
            // Outputs ask for any number at a time.
            let mut out = vec![0.0; 6001];
            for part in out.chunks_mut(37) {
                queue.fill(part, Wish { twice: true, ..Default::default() });
            }
            let worst = (400..6000).map(|i| (out[i] - wave(hz, i as f64 / RATE as f64 / 2.0)).abs()).fold(0.0, f32::max);
            assert!(worst < 0.001, "{hz} Hz is off by {worst}");
        }
    }
}
