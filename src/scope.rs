//! Fixed four-cycle Similarity scope, adapted from cat-plugin-player.
use crate::scope_capture::{Capture, Queue};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// A tick without a fresh window repeats the last column this long, so the gaps between
/// device buffers longer than the tick (8192 frames at 44.1 kHz is 186 ms) are not holes.
const SPECTROGRAM_HOLD: Duration = Duration::from_millis(200);
/// Spectrum and Lissajous publish at twice a 60 Hz display, so each of its frames has a
/// new one although the two clocks are not aligned (ADR 0041).
const FRAME: Duration = Duration::from_micros(8_333);
/// One spectrogram column per frame of a 60 Hz display (ADR 0039).
const COLUMN: Duration = Duration::from_micros(16_667);
/// Recent waveform windows, newest first. Two paced workers of one graph block can be a
/// few milliseconds apart; `display_pair` finds their common window within this depth.
const HISTORY: usize = 16;
/// The worker consumes this much faster than real time, so its lag behind the newest
/// device buffer does not grow when the device clock runs ahead of the system clock.
const PACE: f64 = 1.02;
/// A backlog beyond this is consumed at once, so the producer never meets a full queue
/// (the largest device buffer is 8192 frames).
const MAX_BACKLOG: usize = crate::scope_capture::CAPACITY / 2;

pub struct Display {
    pub samples: Vec<[f32; 2]>,
    pub note: u8,
    pub sample_rate: u32,
    pub shift_samples: f64,
    pub first_sample: u64,
}

struct Shared {
    stop: AtomicBool,
    display: Mutex<VecDeque<Arc<Display>>>,
    spectrum: Mutex<Option<Arc<crate::spectrum::Display>>>,
    lissajous: Mutex<Option<Arc<crate::lissajous::Display>>>,
    spectrogram: Mutex<Option<Arc<crate::spectrogram::Display>>>,
}

pub struct Scope {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl Scope {
    pub fn start(sample_rate: u32) -> Result<(Capture, Self), String> {
        Self::start_capture(sample_rate, false)
    }

    pub fn start_graph(sample_rate: u32) -> Result<(Capture, Self), String> {
        Self::start_capture(sample_rate, true)
    }

    fn start_capture(sample_rate: u32, graph: bool) -> Result<(Capture, Self), String> {
        let queue = Queue::new();
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            display: Mutex::new(VecDeque::with_capacity(HISTORY + 1)),
            spectrum: Mutex::new(None),
            lissajous: Mutex::new(None),
            spectrogram: Mutex::new(None),
        });
        let worker_shared = Arc::clone(&shared);
        let worker_queue = Arc::clone(&queue);
        let worker = thread::Builder::new()
            .name("oscilloscope".into())
            .spawn(move || run(worker_queue, worker_shared, sample_rate, graph))
            .map_err(|e| format!("cannot start oscilloscope: {e}"))?;
        Ok((
            if graph {
                Capture::new_graph(queue)
            } else {
                Capture::new(queue)
            },
            Self {
                shared,
                worker: Some(worker),
            },
        ))
    }

    pub fn display(&self) -> Option<Arc<Display>> {
        self.shared.display.try_lock().ok()?.front().cloned()
    }

    pub fn spectrum(&self) -> Option<Arc<crate::spectrum::Display>> {
        self.shared.spectrum.try_lock().ok()?.clone()
    }

    pub fn lissajous(&self) -> Option<Arc<crate::lissajous::Display>> {
        self.shared.lissajous.try_lock().ok()?.clone()
    }

    pub fn spectrogram(&self) -> Option<Arc<crate::spectrogram::Display>> {
        self.shared.spectrogram.try_lock().ok()?.clone()
    }

    pub fn history(&self) -> Option<VecDeque<Arc<Display>>> {
        Some(self.shared.display.try_lock().ok()?.clone())
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn run(queue: Arc<Queue>, shared: Arc<Shared>, sample_rate: u32, graph: bool) {
    let mut serial = None;
    let mut graph_epoch = None;
    let mut stream = crate::scope_stream::Stream::new(sample_rate, graph);
    let mut spectrum = crate::spectrum::Analyzer::new(sample_rate);
    let mut lissajous = crate::lissajous::Analyzer::new(sample_rate);
    let mut spectrogram = crate::spectrogram::History::new(sample_rate);
    let mut next_frame = Instant::now();
    let mut next_column = Instant::now();
    let mut held: Option<(Arc<crate::spectrum::Display>, Instant)> = None;
    // Device buffers arrive in bursts (4096 frames is 85 ms). Consuming a burst at once
    // leaves one window per burst; consuming at the audio rate gives every frame a new one.
    let mut last_drain = Instant::now();
    let mut credit = 0.0_f64;
    while !shared.stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        credit += (now - last_drain).as_secs_f64() * f64::from(sample_rate) * PACE;
        last_drain = now;
        let backlog = queue.len();
        let due = (credit as usize).max(backlog.saturating_sub(MAX_BACKLOG));
        let mut taken = 0;
        while taken < due {
            let Some(sample) = queue.pop() else {
                break;
            };
            taken += 1;
            let gap = serial.is_some_and(|s: u64| sample.serial != s.wrapping_add(1));
            if gap {
                spectrum.clear();
                *shared.spectrum.lock().unwrap() = None;
                lissajous.clear();
                *shared.lissajous.lock().unwrap() = None;
                held = None;
            }
            spectrum.push(sample.stereo);
            lissajous.push(sample.stereo);
            if gap || sample.note == 128 || (graph && graph_epoch != Some(sample.epoch)) {
                shared.display.lock().unwrap().clear();
            }
            graph_epoch = Some(sample.epoch);
            serial = Some(sample.serial);
            if let Some(frame) = stream.sample(sample) {
                let mut display = shared.display.lock().unwrap();
                display.push_front(Arc::new(frame));
                display.truncate(HISTORY);
            }
        }
        // Credit is not saved up while the queue is empty, so a new burst is paced too.
        credit = if taken < due {
            0.0
        } else {
            (credit - taken as f64).max(0.0)
        };
        if tick(&mut next_frame, FRAME) {
            if let Some(frame) = lissajous.display() {
                *shared.lissajous.lock().unwrap() = Some(Arc::new(frame));
            }
            if let Some(frame) = spectrum.display().map(Arc::new) {
                *shared.spectrum.lock().unwrap() = Some(Arc::clone(&frame));
                held = Some((frame, Instant::now()));
            }
        }
        if tick(&mut next_column, COLUMN) {
            let column = held
                .as_ref()
                .filter(|(_, at)| at.elapsed() < SPECTROGRAM_HOLD)
                .map(|(column, _)| Arc::clone(column));
            *shared.spectrogram.lock().unwrap() = Some(Arc::new(spectrogram.push(column)));
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Whether `next` has come; then schedules the following one a `period` later, so the
/// period does not stretch by the loop's sleep. A missed period is not caught up.
fn tick(next: &mut Instant, period: Duration) -> bool {
    let now = Instant::now();
    if now < *next {
        return false;
    }
    *next += period;
    if *next <= now {
        *next = now + period;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_publishes_four_cycle_stereo() {
        let (mut capture, scope) = Scope::start(8_000).unwrap();
        let audio: Vec<f32> = (0..512)
            .flat_map(|i| {
                let sample = (i as f32 * std::f32::consts::TAU * 440.0 / 8_000.0).sin();
                [sample, -sample]
            })
            .collect();
        capture.record(&audio, 2, &[0x20904564]);
        let deadline = Instant::now() + Duration::from_secs(2);
        while scope.display().is_none() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let frame = scope.display().unwrap();
        assert_eq!(frame.note, 69);
        assert_eq!(frame.samples.len(), crate::scope_trigger::width(8_000, 69));
        assert!(frame.samples.iter().all(|s| s[0] == -s[1]));
    }

    #[test]
    fn worker_publishes_the_spectrum_of_every_sample() {
        let (mut capture, scope) = Scope::start(48_000).unwrap();
        let size = crate::spectrum::FFT_SIZE;
        let audio: Vec<f32> = (0..size)
            .map(|i| (i as f32 * std::f32::consts::TAU * 80.0 / size as f32).sin())
            .collect();
        capture.record(&audio, 1, &[]);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !scope.spectrum().is_some_and(|f| f.bins[80][0] > -0.1) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn worker_appends_each_spectrum_to_the_spectrogram() {
        let (mut capture, scope) = Scope::start(48_000).unwrap();
        let size = crate::spectrum::FFT_SIZE;
        let audio: Vec<f32> = (0..size)
            .map(|i| (i as f32 * std::f32::consts::TAU * 80.0 / size as f32).sin())
            .collect();
        capture.record(&audio, 1, &[]);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !scope.spectrogram().is_some_and(|f| {
            f.columns
                .iter()
                .flatten()
                .any(|column| column.bins[80][0] > -0.1)
        }) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let frame = scope.spectrogram().unwrap();
        assert_eq!(frame.columns.len(), crate::spectrogram::COLUMNS);
    }

    /// A 4096-frame device buffer delivers one burst per ~85 ms, longer than the column tick.
    #[test]
    fn spectrogram_has_no_holes_between_bursts_of_a_large_buffer() {
        let (mut capture, scope) = Scope::start(48_000).unwrap();
        let frames = 4096;
        let audio: Vec<f32> = (0..frames)
            .map(|i| (i as f32 * std::f32::consts::TAU * 80.0 / frames as f32).sin())
            .collect();
        let period = Duration::from_secs_f64(frames as f64 / 48_000.0);
        for _ in 0..16 {
            capture.record(&audio, 1, &[]);
            thread::sleep(period);
        }
        let frame = scope.spectrogram().unwrap();
        let first = frame.columns.iter().position(Option::is_some).unwrap();
        let holes = frame.columns[first..]
            .iter()
            .filter(|c| c.is_none())
            .count();
        assert_eq!(holes, 0, "empty columns while audio keeps arriving");
    }

    #[test]
    fn worker_publishes_the_lissajous_window_of_every_sample() {
        let (mut capture, scope) = Scope::start(8_000).unwrap();
        let audio: Vec<f32> = (0..800).flat_map(|i| [i as f32, -(i as f32)]).collect();
        capture.record(&audio, 2, &[]);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !scope
            .lissajous()
            .is_some_and(|f| f.samples.last() == Some(&[799.0, -799.0]))
        {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let frame = scope.lissajous().unwrap();
        assert_eq!(frame.samples.len(), 400);
        assert_eq!(frame.samples[0], [400.0, -400.0]);
    }
}
