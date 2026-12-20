use super::{Producer, ProducerState};
use crate::{
    lissajous,
    scope_capture::{CAPACITY, Capture, Queue, Sample},
    spectrum::Analyzer,
};
use repl_extension_api::audio::{ComparisonFrame, Endpoint, SpectrumPair};
use std::{
    cell::UnsafeCell,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

mod gain;

#[derive(Clone, Eq, Hash, PartialEq)]
pub struct Pair(pub [Endpoint; 2]);

pub(super) struct Subscription {
    pub producers: [Arc<Producer>; 2],
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    latest: Mutex<Option<Arc<ComparisonFrame>>>,
}

impl Subscription {
    pub fn start(sample_rate: u32) -> Result<Self, String> {
        let queues = [Queue::new(), Queue::new()];
        let producers = queues.each_ref().map(|queue| {
            Arc::new(Producer::Scope(UnsafeCell::new(ProducerState {
                capture: Capture::new_graph(Arc::clone(queue)),
                block: None,
            })))
        });
        let shared = Arc::new(Shared::default());
        let result = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("audio-comparison".into())
            .spawn(move || run(&queues, &result, sample_rate))
            .map_err(|error| format!("cannot start audio comparison: {error}"))?;
        Ok(Self {
            producers,
            shared,
            worker: Some(worker),
        })
    }

    pub fn latest(&self) -> Option<Arc<ComparisonFrame>> {
        self.shared.latest.try_lock().ok()?.clone()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn run(queues: &[Arc<Queue>; 2], shared: &Shared, sample_rate: u32) {
    let mut aligned = Aligned::new(sample_rate);
    while !shared.stop.load(Ordering::Relaxed) {
        let mut discontinuity = false;
        for _ in 0..CAPACITY {
            let Some([pre, post]) = aligned.next(queues, &mut discontinuity) else {
                break;
            };
            aligned.push(pre, post);
        }
        if let Some(frame) = aligned.frame() {
            *shared.latest.lock().unwrap() = Some(Arc::new(frame));
        } else if discontinuity {
            *shared.latest.lock().unwrap() = None;
        }
        thread::park_timeout(Duration::from_millis(16));
    }
}

struct Aligned {
    pending: [Option<Sample>; 2],
    last_serial: Option<u64>,
    pre: Analyzer,
    post: Analyzer,
    lissajous: [lissajous::Analyzer; 2],
    gain: gain::History,
}

impl Aligned {
    fn new(sample_rate: u32) -> Self {
        Self {
            pending: [None; 2],
            last_serial: None,
            pre: Analyzer::new(sample_rate),
            post: Analyzer::new(sample_rate),
            lissajous: std::array::from_fn(|_| lissajous::Analyzer::new(sample_rate)),
            gain: gain::History::new(sample_rate),
        }
    }

    fn next(&mut self, queues: &[Arc<Queue>; 2], discontinuity: &mut bool) -> Option<[Sample; 2]> {
        // The two taps may run in different orders, or on different track workers.
        // Discard only samples whose clock position the other tap has passed.
        loop {
            for (pending, queue) in self.pending.iter_mut().zip(queues) {
                if pending.is_none() {
                    *pending = queue.pop();
                }
            }
            let [Some(pre), Some(post)] = self.pending else {
                return None;
            };
            if pre.serial == post.serial {
                self.pending = [None; 2];
                *discontinuity |= self
                    .last_serial
                    .is_some_and(|last| pre.serial != last.wrapping_add(1));
                return Some([pre, post]);
            }
            self.pending[usize::from(pre.serial > post.serial)] = None;
            *discontinuity = true;
        }
    }

    fn push(&mut self, pre: Sample, post: Sample) {
        if self
            .last_serial
            .is_some_and(|last| pre.serial != last.wrapping_add(1))
        {
            self.pre.clear();
            self.post.clear();
            for analyzer in &mut self.lissajous {
                analyzer.clear();
            }
            self.gain.clear();
        }
        self.last_serial = Some(pre.serial);
        self.pre.push(pre.stereo);
        self.post.push(post.stereo);
        self.lissajous[0].push(pre.stereo);
        self.lissajous[1].push(post.stereo);
        self.gain.push([pre.stereo, post.stereo]);
    }

    fn frame(&mut self) -> Option<ComparisonFrame> {
        let lissajous = [self.lissajous[0].display()?, self.lissajous[1].display()?];
        let spectra = self.pre.display().zip(self.post.display());
        Some(ComparisonFrame {
            spectra: spectra.map(|(pre, post)| SpectrumPair { pre, post }),
            lissajous,
            gain: self.gain.columns(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spectrum::FFT_SIZE;

    #[test]
    fn comparison_uses_only_common_contiguous_samples() {
        let queues = [Queue::new(), Queue::new()];
        let mut captures = queues.each_ref().map(|q| Capture::new_graph(Arc::clone(q)));
        let tone = |i: usize| {
            (std::f32::consts::TAU * (i % FFT_SIZE) as f32 * 80.0 / FFT_SIZE as f32).sin()
        };
        let mut aligned = Aligned::new(48_000);
        let drain = |aligned: &mut Aligned| {
            let mut gap = false;
            while let Some([pre, post]) = aligned.next(&queues, &mut gap) {
                assert_eq!(pre.serial, post.serial);
                aligned.push(pre, post);
            }
            gap
        };
        captures[0].record_graph((0..FFT_SIZE + 16).map(|i| [tone(i), 0.0]), &[], 0);
        captures[1].record_graph((16..FFT_SIZE + 16).map(|i| [0.0, tone(i) * 0.5]), &[], 16);
        assert!(drain(&mut aligned));
        let frame = aligned.frame().unwrap();
        let last = tone(FFT_SIZE + 15);
        assert_eq!(frame.lissajous[0].samples.last(), Some(&[last, 0.0]));
        assert_eq!(frame.lissajous[1].samples.last(), Some(&[0.0, last * 0.5]));
        assert_eq!(frame.gain.len(), FFT_SIZE / 800);
        for [pre, post] in frame.gain {
            assert!(pre.abs() < 0.01);
            assert!((post - pre + 6.0206).abs() < 0.01);
        }
        let pair = frame.spectra.unwrap();
        assert!(pair.pre.bins[80][0].abs() < 0.01);
        assert!((pair.post.bins[80][1] + 6.0206).abs() < 0.01);

        for capture in &mut captures {
            capture.record_graph([[0.0; 2]; 16].into_iter(), &[], 2 * FFT_SIZE as u64);
        }
        assert!(drain(&mut aligned));
        let frame = aligned.frame().unwrap();
        assert!(frame.spectra.is_none());
        assert!(frame.gain.is_empty());
        assert!(
            frame
                .lissajous
                .iter()
                .all(|trace| trace.samples == [[0.0; 2]; 16])
        );
    }
}
