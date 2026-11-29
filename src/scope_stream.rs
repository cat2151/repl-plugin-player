//! Consume every source sample and publish consecutive complete scope windows.
use crate::scope::Display;
use crate::scope_boundary::Boundary;
use crate::scope_capture::{Sample, GRAPH_OUTPUT, UNPITCHED};
use crate::scope_drift::Drift;
use crate::scope_trigger;

/// Windows start this often when the pitch allows, twice a 60 Hz display, so each of its
/// frames has a new one. A pitched window moves by whole cycles, so its phase stays.
const WINDOWS_PER_SECOND: f64 = 120.0;

/// How far each window starts after the previous one; never more than its `width`.
fn step(rate: u32, width: usize, unpitched: bool) -> usize {
    let interval = f64::from(rate) / WINDOWS_PER_SECOND;
    if unpitched {
        return (interval.ceil() as usize).clamp(1, width);
    }
    let period = width as f64 / 4.0;
    let cycles = (interval / period).ceil().clamp(1.0, 4.0);
    ((cycles * period).round() as usize).clamp(1, width)
}

pub struct Stream {
    rate: u32,
    graph: bool,
    graph_locked: bool,
    key: Option<(u64, u8)>,
    serial: Option<u64>,
    samples: Vec<[f32; 2]>,
    boundary: Boundary,
    drift: Drift,
}

impl Stream {
    pub fn new(rate: u32, graph: bool) -> Self {
        Self {
            rate,
            graph,
            graph_locked: false,
            key: None,
            serial: None,
            samples: Vec::new(),
            boundary: Boundary::default(),
            drift: Drift::default(),
        }
    }

    pub fn sample(&mut self, sample: Sample) -> Option<Display> {
        if self
            .serial
            .is_some_and(|s| sample.serial != s.wrapping_add(1))
            || sample.note == 128
        {
            self.samples.clear();
            self.boundary.reset();
            self.drift.reset();
            self.graph_locked = false;
            self.key = None;
        }
        self.serial = Some(sample.serial);
        if sample.note == 128 {
            return None;
        }
        let note = sample.note;
        let key = (sample.epoch, note);
        if self.key != Some(key) {
            self.samples.clear();
            self.key = Some(key);
            if self.graph {
                self.boundary.reset();
                self.drift.reset();
                self.graph_locked = false;
            }
        }
        let unpitched = matches!(note, UNPITCHED | GRAPH_OUTPUT);
        let width = if unpitched {
            (self.rate as usize / 50).max(2)
        } else {
            scope_trigger::width(self.rate, note)
        };
        let step = step(self.rate, width, unpitched);
        // Align all graph taps to one sample clock, even when subscriptions start
        // at different times or one tap drops a block.
        if self.graph && self.samples.is_empty() && !sample.serial.is_multiple_of(step as u64) {
            return None;
        }
        self.samples.push(sample.stereo);
        if self.samples.len() < width {
            return None;
        }
        let first_sample = sample.serial.wrapping_sub(width as u64 - 1);
        if unpitched {
            let samples = self.samples.clone();
            self.samples.drain(..step);
            return Some(Display {
                samples,
                note,
                sample_rate: self.rate,
                shift_samples: 0.0,
                first_sample,
            });
        }
        let record = self.boundary.observe(
            sample.epoch,
            note,
            sample.serial + 1,
            &self.samples[..width],
        );
        // A graph tap can start before the first audible note. Acquire its phase
        // reference from the first reliable window, including stereo selection.
        if self.graph && !self.graph_locked {
            self.graph_locked = record.measured.phase.is_some();
            if !self.graph_locked {
                self.boundary.reset();
            }
        }
        let shift = self.drift.observe(&record, self.rate);
        let result = Display {
            samples: self.samples[..width].to_vec(),
            note,
            sample_rate: self.rate,
            shift_samples: shift * width as f64 / 4.0,
            first_sample,
        };
        self.samples.drain(..step);
        Some(result)
    }
}

#[cfg(test)]
#[path = "scope_stream_tests.rs"]
mod tests;
