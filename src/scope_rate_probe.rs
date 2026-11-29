//! How often each visualizer's published frame changes while device buffers arrive in
//! bursts. Run: `cargo test --release scope_rate_probe -- --ignored --nocapture`.
use crate::scope::Scope;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;
const NOTE: u8 = 69;
const SECONDS: f64 = 3.0;

#[derive(Default)]
struct Count {
    last: usize,
    changes: u32,
    at: Option<Instant>,
    max_gap: Duration,
}

impl Count {
    fn see<T>(&mut self, frame: Option<Arc<T>>) {
        let Some(frame) = frame else { return };
        let ptr = Arc::as_ptr(&frame) as usize;
        if ptr == self.last {
            return;
        }
        self.last = ptr;
        self.changes += 1;
        let now = Instant::now();
        if let Some(at) = self.at {
            self.max_gap = self.max_gap.max(now - at);
        }
        self.at = Some(now);
    }
}

fn measure(frames: usize) -> String {
    let (mut capture, scope) = Scope::start_graph(RATE).unwrap();
    let period = Duration::from_secs_f64(frames as f64 / RATE as f64);
    let producer = thread::spawn(move || {
        let start = Instant::now();
        let mut first = 0u64;
        let mut block = 0u32;
        while start.elapsed().as_secs_f64() < SECONDS + 0.5 {
            let audio = (0..frames).map(|i| {
                let t = (first + i as u64) as f32 / RATE as f32;
                let v = (t * std::f32::consts::TAU * 440.0).sin();
                [v, -v]
            });
            capture.update_graph_note(NOTE);
            capture.record_graph(audio, &[NOTE], first);
            first += frames as u64;
            block += 1;
            let next = start + period * block;
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    });
    thread::sleep(Duration::from_millis(500));
    let mut counts: [Count; 4] = Default::default();
    let start = Instant::now();
    while start.elapsed().as_secs_f64() < SECONDS {
        counts[0].see(scope.display());
        counts[1].see(scope.lissajous());
        counts[2].see(scope.spectrum());
        counts[3].see(scope.spectrogram());
        thread::sleep(Duration::from_millis(2));
    }
    producer.join().unwrap();
    let names = ["scope", "lissajous", "spectrum", "spectrogram"];
    let rows: Vec<String> = names
        .iter()
        .zip(&counts)
        .map(|(name, c)| {
            format!(
                "{name}: {:.1}/s, max gap {} ms",
                c.changes as f64 / SECONDS,
                c.max_gap.as_millis()
            )
        })
        .collect();
    format!(
        "{frames} frames ({:.1} ms): {}",
        period.as_secs_f64() * 1e3,
        rows.join("; ")
    )
}

#[test]
#[ignore]
fn scope_rate_probe() {
    for frames in [1024, 4096] {
        println!("{}", measure(frames));
    }
}
