//! Peak correction at the pad instances and those of browsed patches, and limiting at the final mix.
mod measurement;
#[cfg(test)]
mod tests;

use crate::level::{Level, Sample, MAX_CHANNELS};
use measurement::{Measurement, Reference};
use std::{
    cell::RefCell,
    ffi::c_void,
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering::SeqCst},
        Mutex,
    },
};

const MAX_INSTANCES: usize = 16;
const MASTER: i32 = -2;
const GLIDE_SECONDS: f64 = 0.05;

struct Slot {
    /// The instance and its revision in one word (see [`key`]); 0 is a free slot. The audio
    /// thread never sees an instance with another one's revision.
    key: AtomicU64,
    state: Mutex<Option<Instance>>,
    meter: Meter,
}

type Slots = [Slot; MAX_INSTANCES];
const fn free() -> Slots {
    [const {
        Slot {
            key: AtomicU64::new(0),
            state: Mutex::new(None),
            meter: Meter::new(),
        }
    }; MAX_INSTANCES]
}
static PADS: Slots = free();
/// The instances whose patch was chosen in the browser.
static PATCHES: Slots = free();
/// The last revision given out. Only the control thread counts it up.
static REVISION: AtomicU32 = AtomicU32::new(0);
/// The master limiter's revision; 0 is off.
static MASTER_REVISION: AtomicU32 = AtomicU32::new(0);
static MASTER_METER: Meter = Meter::new();

fn key(revision: u32, instance: i32) -> u64 {
    (u64::from(revision) << 32) | u64::from(instance as u32)
}

fn revision_of(key: u64) -> u32 {
    (key >> 32) as u32
}

/// The slot of an instance and the key it has now.
fn find(instance: i32) -> Option<(&'static Slot, u64, Reference)> {
    find_in(&PADS, instance)
        .map(|(slot, key)| (slot, key, Reference::Onset))
        .or_else(|| find_in(&PATCHES, instance).map(|(slot, key)| (slot, key, Reference::Loudest)))
}

fn find_in(slots: &'static Slots, instance: i32) -> Option<(&'static Slot, u64)> {
    slots.iter().find_map(|slot| {
        let key = slot.key.load(SeqCst);
        (key != 0 && key as u32 == instance as u32).then_some((slot, key))
    })
}

fn unused(slots: &Slots) -> bool {
    slots.iter().all(|slot| slot.key.load(SeqCst) == 0)
}

// Publish a block's applied gain and its revision together so a reader cannot
// mistake an in-flight block from the previous session for a current one.
struct Meter(AtomicU64);

impl Meter {
    const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    fn publish(&self, revision: u32, gain: f32) {
        let bits = (u64::from(revision) << 32) | u64::from(gain.to_bits());
        self.0.store(bits, std::sync::atomic::Ordering::Relaxed);
    }

    fn read(&self, revision: u32) -> f32 {
        let bits = self.0.load(std::sync::atomic::Ordering::Relaxed);
        if revision != 0 && revision_of(bits) == revision {
            f32::from_bits(bits as u32)
        } else {
            f32::NAN
        }
    }
}

// Called on the control thread. NaN means no sample for this session.
#[no_mangle]
pub extern "C" fn repl_pad_gain_read(instance: i32) -> f32 {
    if instance == MASTER {
        MASTER_METER.read(MASTER_REVISION.load(SeqCst))
    } else if instance >= 0 {
        find(instance).map_or(f32::NAN, |(slot, key, _)| slot.meter.read(revision_of(key)))
    } else {
        f32::NAN
    }
}

thread_local! {
    static LIMITER: RefCell<Option<(u32, f64, Level)>> = const { RefCell::new(None) };
}

/// Called only by the control thread. An instance that stays in the list keeps its gain, so
/// that the pads already playing don't jump when another joins. An empty list turns it off.
#[no_mangle]
pub unsafe extern "C" fn repl_pad_gain_set(ids: *const i32, count: usize) -> bool {
    unsafe { set(&PADS, ids, count) }
}

/// [`repl_pad_gain_set`] for the instances of browsed patches, a list of its own. These are
/// also lowered, and keep the balance of their notes.
#[no_mangle]
pub unsafe extern "C" fn repl_patch_gain_set(ids: *const i32, count: usize) -> bool {
    unsafe { set(&PATCHES, ids, count) }
}

unsafe fn set(slots: &'static Slots, ids: *const i32, count: usize) -> bool {
    if count > MAX_INSTANCES || (count != 0 && ids.is_null()) {
        return false;
    }
    let ids = if count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(ids, count) }
    };
    if ids
        .iter()
        .enumerate()
        .any(|(i, id)| *id < 0 || ids[..i].contains(id))
    {
        return false;
    }
    let next = || {
        let revision = REVISION.load(SeqCst).checked_add(1).unwrap_or(1);
        REVISION.store(revision, SeqCst);
        revision
    };
    // The limiter covers every block that has a raised instance.
    if !ids.is_empty() && MASTER_REVISION.load(SeqCst) == 0 {
        MASTER_REVISION.store(next(), SeqCst);
    }
    for slot in slots {
        let key = slot.key.load(SeqCst);
        if key != 0 && !ids.contains(&(key as u32 as i32)) {
            slot.key.store(0, SeqCst);
        }
    }
    for &id in ids {
        if find_in(slots, id).is_none() {
            if let Some(free) = slots.iter().find(|slot| slot.key.load(SeqCst) == 0) {
                free.key.store(key(next(), id), SeqCst);
            }
        }
    }
    if unused(&PADS) && unused(&PATCHES) {
        MASTER_REVISION.store(0, SeqCst);
    }
    true
}

struct Instance {
    revision: u32,
    rate: f64,
    measurement: Measurement,
    gain: f64,
}

impl Instance {
    fn new(revision: u32, rate: f64, reference: Reference) -> Self {
        Self {
            revision,
            rate,
            measurement: Measurement::new(rate, reference),
            gain: 1.0,
        }
    }

    fn process<T: Sample>(&mut self, channels: &mut [&mut [T]], frames: usize, events: &[u32]) {
        self.measurement.events(events);
        let peak = channels
            .iter()
            .flat_map(|samples| samples.iter())
            .map(|sample| sample.get().abs())
            .filter(|peak| peak.is_finite())
            .fold(0.0, f64::max);
        let target = self.measurement.observe(peak, frames, self.gain);
        // Apply a lower ceiling before this block's peak reaches the mix.
        self.gain = self.gain.min(target);
        let next = self.gain
            + (target - self.gain) * (1.0 - (-(frames as f64) / (self.rate * GLIDE_SECONDS)).exp());
        let step = (next - self.gain) / frames as f64;
        for samples in channels {
            let mut gain = self.gain;
            for sample in samples.iter_mut() {
                let raw = sample.get();
                gain += step;
                if raw.is_finite() {
                    *sample = T::put(raw * gain);
                } else {
                    *sample = T::put(0.0);
                }
            }
        }
        self.gain = next;
    }
}

fn limit<T: Sample>(level: &mut Level, channels: &mut [&mut [T]], frames: usize) -> f32 {
    let mut gain = 1.0;
    for frame in 0..frames {
        let mut peak: f64 = 0.0;
        for samples in channels.iter_mut() {
            let sample = &mut samples[frame];
            let raw = sample.get();
            if raw.is_finite() {
                peak = peak.max(raw.abs());
            } else {
                *sample = T::put(0.0);
            }
        }
        gain = level.limit(peak);
        for samples in channels.iter_mut() {
            samples[frame] = T::put(samples[frame].get() * gain);
        }
    }
    gain as f32
}

struct Block<'a> {
    frames: usize,
    rate: f64,
    revision: u32,
    events: &'a [u32],
    /// The instance's slot and key; none for the master.
    slot: Option<(&'a Slot, u64, Reference)>,
}

impl Block<'_> {
    unsafe fn process<T: Sample>(&self, out: *const *mut T, count: usize) {
        let mut channels: [&mut [T]; MAX_CHANNELS] = Default::default();
        let mut used = 0;
        for i in 0..count {
            let samples = unsafe { *out.add(i) };
            if !samples.is_null() {
                channels[used] = unsafe { std::slice::from_raw_parts_mut(samples, self.frames) };
                used += 1;
            }
        }
        if used == 0 {
            return;
        }
        let channels = &mut channels[..used];
        if let Some((slot, key, reference)) = self.slot {
            // A track can change workers. Keep its state with the slot and never wait.
            let Ok(mut state) = slot.state.try_lock() else {
                return;
            };
            if slot.key.load(SeqCst) != key {
                return;
            }
            if state
                .as_ref()
                .is_none_or(|s| s.revision != self.revision || s.rate != self.rate)
            {
                *state = Some(Instance::new(self.revision, self.rate, reference));
            }
            if let Some(instance) = state.as_mut() {
                instance.process(channels, self.frames, self.events);
                slot.meter.publish(self.revision, instance.gain as f32);
            }
        } else {
            LIMITER.with_borrow_mut(|state| {
                if state
                    .as_ref()
                    .is_none_or(|(rev, rate, _)| *rev != self.revision || *rate != self.rate)
                {
                    let mut level = Level::default();
                    level.prepare(self.rate);
                    *state = Some((self.revision, self.rate, level));
                }
                if let Some((_, _, level)) = state.as_mut() {
                    MASTER_METER.publish(self.revision, limit(level, channels, self.frames));
                }
            });
        }
    }
}

// UAPMD supplies disjoint writable planar buffers and the actual delivered MIDI block.
#[no_mangle]
pub unsafe extern "C" fn repl_pad_gain_process(
    instance: i32,
    out: *const *mut c_void,
    count: usize,
    frames: usize,
    rate: f64,
    wide: bool,
    events: *const u32,
    words: usize,
) {
    if frames == 0 || !(1..=MAX_CHANNELS).contains(&count) || !rate.is_finite() || rate <= 0.0 {
        return;
    }
    let (slot, revision) = if instance == MASTER {
        let revision = MASTER_REVISION.load(SeqCst);
        if revision == 0 {
            return;
        }
        (None, revision)
    } else if instance >= 0 {
        let Some((slot, key, reference)) = find(instance) else {
            return;
        };
        (Some((slot, key, reference)), revision_of(key))
    } else {
        return;
    };
    let events = if words == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(events, words) }
    };
    let block = Block {
        frames,
        rate,
        revision,
        events,
        slot,
    };
    if wide {
        unsafe { block.process::<f64>(out.cast(), count) };
    } else {
        unsafe { block.process::<f32>(out.cast(), count) };
    }
}
