//! Sound out. A ring of samples is filled by the reader and emptied by macOS;
//! how far macOS has emptied it is the only thing we call "reading".

use crate::voice::RATE;
use crate::world::{AtomicBool, AtomicU64, AtomicUsize, Instant, thread};
use std::ffi::c_void;
use std::ptr::null;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::*};
use std::time::Duration;

/// Ten seconds of speech.
pub const ROOM: usize = RATE * 10;

/// How many samples on each side count for one that the output wants.
const REACH: usize = 16;
const PHASES: usize = 64;
const RING: usize = ROOM + 4 * REACH;

/// Turns our samples into those of an output with another rate. macOS can do
/// this too, but only hands over sound that is 0.7 ms older.
pub struct Stretch {
    rate: usize,
    /// How much each neighbour counts, for places between two samples.
    weights: Vec<[f32; 2 * REACH]>,
}

impl Stretch {
    pub fn new(rate: usize) -> Self {
        // An output slower than the voice cannot carry its highest sounds.
        let cut = (rate as f64 / RATE as f64).min(1.0);
        let row = |phase: usize| {
            let row: [f64; 2 * REACH] = std::array::from_fn(|k| {
                let away = (k as f64 + 1.0 - REACH as f64) - phase as f64 / PHASES as f64;
                let turn = std::f64::consts::PI * away;
                // Blackman's window, so that what is left over stays below hearing.
                let part = turn / REACH as f64;
                let window = if away.abs() < REACH as f64 { 0.42 + 0.5 * part.cos() + 0.08 * (2.0 * part).cos() } else { 0.0 };
                window * if away == 0.0 { 1.0 } else { (cut * turn).sin() / (cut * turn) }
            });
            let sum: f64 = row.iter().sum();
            row.map(|weight| (weight / sum) as f32)
        };
        Stretch { rate, weights: (0..=PHASES).map(row).collect() }
    }

    /// The sound `past` steps of the output after a sample of ours.
    fn at(&self, past: usize, sample: impl Fn(usize) -> f32) -> f32 {
        if self.rate == RATE {
            return sample(REACH - 1);
        }
        let place = past as f32 / self.rate as f32 * PHASES as f32;
        let (row, rest) = (place as usize, place.fract());
        let near = self.weights[row].iter().zip(&self.weights[row + 1]);
        near.enumerate().map(|(k, (a, b))| (a + (b - a) * rest) * sample(k)).sum()
    }
}

pub struct Queue {
    ring: Box<[AtomicU32]>,
    /// Samples ever written, and ever taken by the output.
    written: AtomicU64,
    taken: AtomicU64,
    /// Samples before this one are to be dropped.
    skip: AtomicU64,
    /// How far the output is past the last sample taken, in parts of its rate.
    past: AtomicUsize,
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
            past: AtomicUsize::new(0),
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
        self.past.store(0, Release);
    }
    /// Lets go of old sound. Only while no output is running and nothing waits.
    pub fn empty(&self) {
        crate::memory::empty(&self.ring);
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

    /// Fills `out` with the next samples, the first of which will be played
    /// `ahead` from now. Runs on the system's sound thread: no locks, no
    /// memory, no waiting.
    pub fn fill(&self, out: &mut [f32], stretch: &Stretch, ahead: Duration) {
        // 50 dB below the loudest sound there can be.
        const AUDIBLE: f32 = 0.003_162;
        let ramp = 1.0 / (stretch.rate as f32 * 0.008);
        self.asked.fetch_add(1, Relaxed);
        let written = self.written.load(Acquire);
        let skip = self.skip.load(Acquire);
        let mut taken = self.taken.load(Relaxed);
        let mut past = self.past.load(Relaxed);
        let mut gain = f32::from_bits(self.gain.load(Relaxed));
        // New sound begins softly by itself; only going on after a pause needs
        // the ramp. New sound that is held is not heard at all.
        if taken == skip {
            gain = if self.hold.load(Relaxed) { 0.0 } else { 1.0 };
        }
        let mut sum = 0.0;
        let mut loud = None;
        for (i, v) in out.iter_mut().enumerate() {
            // Dropped sound fades out first, so that stopping never clicks.
            let dropped = taken < skip;
            let target = if dropped || self.hold.load(Relaxed) { 0.0 } else { 1.0 };
            gain = if gain < target { (gain + ramp).min(target) } else { (gain - ramp).max(target) };
            if dropped && gain == 0.0 {
                (taken, past) = (skip, 0);
            }
            *v = 0.0;
            if taken < written && (gain > 0.0 || target > 0.0) {
                let known = if taken < skip { 0 } else { skip }..written;
                *v = gain
                    * stretch.at(past, |k| {
                        let at = (taken + k as u64 + 1).wrapping_sub(REACH as u64);
                        if known.contains(&at) { f32::from_bits(self.ring[at as usize % RING].load(Relaxed)) } else { 0.0 }
                    });
                past += RATE;
                taken += (past / stretch.rate) as u64;
                past %= stretch.rate;
            }
            sum += *v * *v;
            if loud.is_none() && v.abs() > AUDIBLE {
                loud = Some(i);
            }
        }
        if let Some(i) = loud
            && self.first.load(Relaxed) == 0
        {
            self.ahead.store(ahead.as_micros() as u64 + (i * 1_000_000 / stretch.rate) as u64, Relaxed);
            self.first.store(self.born.elapsed().as_micros() as u64 + 1, Release);
        }
        self.taken.store(taken, Release);
        self.past.store(past, Relaxed);
        self.gain.store(gain.to_bits(), Relaxed);
        self.level.store((sum / out.len().max(1) as f32).sqrt().to_bits(), Relaxed);
        if self.silent {
            out.fill(0.0);
        }
    }
}

/// Something that empties a queue at the pace of real sound.
pub trait Output: Send {
    /// Done once beforehand: what takes long only the first time.
    fn warm(&mut self) {}
    fn start(&mut self, queue: &Arc<Queue>) -> Result<(), String>;
    fn stop(&mut self);
    /// The user picked another output, which has to be started anew.
    fn has_moved(&self) -> bool {
        false
    }
    /// How long after a sample has reached the output it is heard.
    fn delay(&self) -> Duration {
        Duration::ZERO
    }
}

/// For tests: takes the sound at the pace of a real output and plays it nowhere.
/// Every sound output that is opened costs the whole Mac memory.
#[derive(Default)]
pub struct Nowhere(Option<Arc<AtomicBool>>);

impl Output for Nowhere {
    fn start(&mut self, queue: &Arc<Queue>) -> Result<(), String> {
        self.stop();
        let (on, queue, start) = (Arc::new(AtomicBool::new(true)), queue.clone(), Instant::now());
        self.0 = Some(on.clone());
        thread::spawn(move || {
            let (mut out, plain, mut taken) = ([0.0; RATE / 200], Stretch::new(RATE), 0);
            while on.load(Acquire) {
                while taken < (start.elapsed().as_secs_f64() * RATE as f64) as usize {
                    queue.fill(&mut out, &plain, Duration::ZERO);
                    taken += out.len();
                }
                thread::sleep(Duration::from_millis(4));
            }
        });
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(on) = self.0.take() {
            on.store(false, Release);
        }
    }
}

impl Drop for Nowhere {
    fn drop(&mut self) {
        self.stop();
    }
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
/// The start of an `AudioTimeStamp`.
#[repr(C)]
struct Moment {
    sample: f64,
    host: u64,
}
type Raw = *const c_void;
type Play = extern "C" fn(u32, *const Moment, Raw, Raw, *mut Buffers, *const Moment, Raw) -> i32;

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(object: u32, address: *const [u32; 3], more: u32, extra: Raw, size: *mut u32, data: *mut c_void) -> i32;
    fn AudioObjectSetPropertyData(object: u32, address: *const [u32; 3], more: u32, extra: Raw, size: u32, data: Raw) -> i32;
    fn AudioDeviceCreateIOProcID(device: u32, play: Play, feed: Raw, id: *mut Raw) -> i32;
    fn AudioDeviceDestroyIOProcID(device: u32, id: Raw) -> i32;
    fn AudioDeviceStart(device: u32, id: Raw) -> i32;
    fn AudioDeviceStop(device: u32, id: Raw) -> i32;
}
unsafe extern "C" {
    fn mach_absolute_time() -> u64;
    fn mach_timebase_info(info: *mut [u32; 2]) -> i32;
}

const fn code(text: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*text)
}

/// Up to `N` values of a property, and how many there are.
/// SAFETY: `T` must be the type of this property.
unsafe fn values<T: Copy + Default, const N: usize>(object: u32, id: &[u8; 4], scope: &[u8; 4]) -> ([T; N], usize) {
    let (mut values, mut size) = ([T::default(); N], (N * size_of::<T>()) as u32);
    // SAFETY: the call writes at most `size` bytes.
    let problem = unsafe { AudioObjectGetPropertyData(object, &[code(id), code(scope), 0], 0, null(), &mut size, (&raw mut values).cast()) };
    (values, if problem == 0 { size as usize / size_of::<T>() } else { 0 })
}
fn number(object: u32, id: &[u8; 4], scope: &[u8; 4]) -> u32 {
    // SAFETY: only used for properties that are 32-bit numbers.
    unsafe { values::<u32, 1>(object, id, scope).0[0] }
}
fn rate(device: u32) -> f64 {
    // SAFETY: a rate is one `f64`.
    unsafe { values::<f64, 1>(device, b"nsrt", b"glob").0[0] }
}

/// For measuring: the Mac's own speakers, whatever is chosen.
pub fn wants_own() -> bool {
    std::env::var_os("INFOTRANSFER_OWN_SPEAKERS").is_some()
}

/// The output that the user chose.
fn chosen() -> u32 {
    if wants_own() {
        // SAFETY: a list of 32-bit numbers.
        let (all, count) = unsafe { values::<u32, 32>(1, b"dev#", b"glob") };
        let own = |device: &&u32| number(**device, b"tran", b"glob") == code(b"bltn") && number(**device, b"stm#", b"outp") != 0;
        return all[..count].iter().find(own).copied().unwrap_or(0);
    }
    number(1, b"dOut", b"glob")
}

/// What the sound thread needs to know.
struct Feed {
    queue: Arc<Queue>,
    stretch: Stretch,
    /// The channels for left and right, counted from 0.
    sides: [u32; 2],
    /// Nanoseconds in a tick of the Mac's clock.
    tick: f64,
}

/// Gives the output its next samples: the same on the left and the right.
extern "C" fn play(_: u32, _: *const Moment, _: Raw, _: Raw, out: *mut Buffers, moment: *const Moment, feed: Raw) -> i32 {
    // SAFETY: `Speakers` keeps the feed alive while the output runs, and macOS
    // passes `count` buffers with 32-bit floating point samples.
    unsafe {
        let feed = &*(feed as *const Feed);
        let all = std::slice::from_raw_parts_mut(&raw mut (*out).first, (*out).count as usize);
        let frames = all.first().map_or(0, |b| b.size / 4 / b.channels.max(1)) as usize;
        let ahead = Duration::from_nanos(((*moment).host.saturating_sub(mach_absolute_time()) as f64 * feed.tick) as u64);
        let mut mono = [0.0; 512];
        for start in (0..frames).step_by(mono.len()) {
            let mono = &mut mono[..(frames - start).min(512)];
            feed.queue.fill(mono, &feed.stretch, ahead + Duration::from_secs_f64(start as f64 / feed.stretch.rate as f64));
            let mut channel = 0;
            for buffer in all.iter().filter(|b| !b.data.is_null()) {
                let width = buffer.channels as usize;
                let samples = std::slice::from_raw_parts_mut(buffer.data, buffer.size as usize / 4);
                for side in 0..buffer.channels {
                    let on = feed.sides.contains(&(channel + side));
                    let places = samples.iter_mut().skip(start * width + side as usize).step_by(width);
                    places.zip(&*mono).for_each(|(place, v)| *place = if on { *v } else { 0.0 });
                }
                channel += buffer.channels;
            }
        }
    }
    0
}

struct Open {
    device: u32,
    rate: f64,
    id: Raw,
    /// The sound thread reads this through a pointer.
    _feed: Box<Feed>,
}

/// The Mac's current sound output.
#[derive(Default)]
pub struct Speakers {
    open: Option<Open>,
    delay: Duration,
}

// SAFETY: the device is only touched through `&mut self`, by one thread at a time.
unsafe impl Send for Speakers {}

impl Output for Speakers {
    /// The first question to the sound system takes 60 ms, the next ones nothing.
    fn warm(&mut self) {
        chosen();
    }

    fn start(&mut self, queue: &Arc<Queue>) -> Result<(), String> {
        self.stop();
        let fail = |what: &str, code: i32| if code == 0 { Ok(()) } else { Err(format!("{what} ({code})")) };
        let device = chosen();
        let rate = rate(device);
        if device == 0 || rate < 8000.0 {
            return Err("no sound output".into());
        }
        // SAFETY: the types are those of the properties. The feed outlives the
        // output, which `stop` ends before it drops the feed.
        unsafe {
            let (sides, known) = values::<u32, 2>(device, b"dch2", b"outp");
            let sides = if known == 2 { sides.map(|side| side.saturating_sub(1)) } else { [0, 1] };
            let mut tick = [1; 2];
            mach_timebase_info(&mut tick);
            let feed = Box::new(Feed { queue: queue.clone(), stretch: Stretch::new(rate as usize), sides, tick: tick[0] as f64 / tick[1] as f64 });
            // With the usual 512 samples at a time every reading starts 21 ms
            // later. An output that cannot do 16 keeps its own number.
            let step = 16u32;
            AudioObjectSetPropertyData(device, &[code(b"fsiz"), code(b"glob"), 0], 0, null(), 4, (&raw const step).cast());
            let mut id = null();
            fail("open", AudioDeviceCreateIOProcID(device, play, (&raw const *feed).cast(), &mut id))?;
            self.open = Some(Open { device, rate, id, _feed: feed });
            fail("start", AudioDeviceStart(device, id))?;
        }
        let late = number(device, b"ltnc", b"outp") + number(number(device, b"stm#", b"outp"), b"ltnc", b"glob");
        self.delay = Duration::from_secs_f64((f64::from(late) / rate).min(0.5));
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(open) = self.open.take() {
            // SAFETY: `start` made this id for this device.
            unsafe {
                AudioDeviceStop(open.device, open.id);
                AudioDeviceDestroyIOProcID(open.device, open.id);
            }
        }
    }

    fn has_moved(&self) -> bool {
        self.open.as_ref().is_some_and(|open| open.device != chosen() || open.rate != rate(open.device))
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

    fn plain() -> Stretch {
        Stretch::new(RATE)
    }

    #[test]
    fn the_output_that_plays_nowhere_takes_sound_as_fast_as_a_real_one_until_it_is_stopped() {
        crate::sim::once(0, 0, || {
            let queue = Arc::new(Queue::new(false));
            queue.write(&vec![0.5; RATE]);
            queue.hold(false);
            let mut output = Nowhere::default();
            output.start(&queue).unwrap();
            crate::sim::wait(0.5);
            let taken = queue.taken() as f64 / RATE as f64;
            assert!((0.4..0.52).contains(&taken), "{taken} seconds");
            drop(output);
            crate::sim::wait(0.05);
            let taken = queue.taken();
            crate::sim::wait(0.5);
            assert_eq!(queue.taken(), taken);
        });
    }

    #[test]
    fn sound_comes_out_in_order_and_holding_loses_nothing() {
        let queue = Queue::new(false);
        let wave: Vec<f32> = (0..5000).map(|i| 0.1 + i as f32 / 1e5).collect();
        assert_eq!(queue.write(&wave), 5000);
        let mut out = vec![0.0; 512];
        queue.fill(&mut out, &plain(), Duration::ZERO);
        assert!(out.iter().all(|v| *v == 0.0) && queue.taken() == 0, "held sound must not move");
        queue.hold(false);
        queue.fill(&mut out, &plain(), Duration::ZERO);
        assert_eq!(out[500], wave[500]);
        queue.hold(true);
        queue.fill(&mut out, &plain(), Duration::ZERO);
        let paused = queue.taken();
        queue.fill(&mut out, &plain(), Duration::ZERO);
        assert_eq!(queue.taken(), paused);
        queue.hold(false);
        queue.fill(&mut out, &plain(), Duration::ZERO);
        assert_eq!(queue.taken(), paused + 512);
    }

    #[test]
    fn clearing_fades_out_and_then_plays_only_new_sound() {
        let queue = Queue::new(false);
        queue.write(&[0.5; 4000]);
        queue.hold(false);
        let mut out = vec![0.0; 400];
        queue.fill(&mut out, &plain(), Duration::ZERO);
        queue.clear();
        queue.write(&[-0.25; 4000]);
        let mut next = vec![0.0; 1000];
        queue.fill(&mut next, &plain(), Duration::ZERO);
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
    fn every_output_gets_the_same_sound() {
        let wave = |hz: f64, at: f64| (0.25 * (std::f64::consts::TAU * hz * at).sin()) as f32;
        for (rate, hz) in [(48_000, 200.0), (48_000, 3000.0), (48_000, 9000.0), (44_100, 5000.0), (96_000, 5000.0), (16_000, 1000.0)] {
            let (queue, stretch) = (Queue::new(false), Stretch::new(rate));
            let sound: Vec<f32> = (0..4000).map(|i| wave(hz, i as f64 / RATE as f64)).collect();
            queue.write(&sound);
            queue.hold(false);
            // Outputs ask for any number at a time.
            let mut out = vec![0.0; rate / 8];
            for part in out.chunks_mut(37) {
                queue.fill(part, &stretch, Duration::ZERO);
            }
            assert_eq!(queue.taken() as usize, out.len() * RATE / rate);
            let worst = (rate / 100..rate / 8).map(|i| (out[i] - wave(hz, i as f64 / rate as f64)).abs()).fold(0.0, f32::max);
            assert!(worst < 0.001, "{hz} Hz at {rate} is off by {worst}");
        }
    }

    #[test]
    fn sound_too_high_for_a_slow_output_is_left_out() {
        let (queue, stretch) = (Queue::new(false), Stretch::new(16_000));
        let sound: Vec<f32> = (0..4000).map(|i| 0.25 * (std::f32::consts::TAU * 11_500.0 * i as f32 / RATE as f32).sin()).collect();
        queue.write(&sound);
        queue.hold(false);
        let mut out = vec![0.0; 2000];
        queue.fill(&mut out, &stretch, Duration::ZERO);
        let loudest = out[200..].iter().fold(0.0f32, |most, v| most.max(v.abs()));
        assert!(loudest < 0.01, "{loudest} would be heard as another sound");
    }
}
