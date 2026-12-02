//! Rolling stereo window for the Lissajous pane, computed on the scope worker.
//! Adapted from cat-plugin-player 82091dc `shared/lissajous.rs`, without its correlation meter.
pub use repl_extension_api::audio::LissajousFrame as Display;
use std::collections::VecDeque;

pub struct Analyzer {
    samples: VecDeque<[f32; 2]>,
    capacity: usize,
    dirty: bool,
}

impl Analyzer {
    /// Keeps the last 50 ms, at most 4096 samples.
    pub fn new(sample_rate: u32) -> Self {
        let capacity = (sample_rate as usize / 20).clamp(2, 4096);
        Self {
            samples: VecDeque::with_capacity(capacity),
            capacity,
            dirty: false,
        }
    }

    pub fn clear(&mut self) {
        self.samples.clear();
        self.dirty = false;
    }

    pub fn push(&mut self, stereo: [f32; 2]) {
        if self.samples.len() == self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back(stereo);
        self.dirty = true;
    }

    /// The window, when a sample arrived since the last call.
    pub fn display(&mut self) -> Option<Display> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        Some(Display {
            samples: self.samples.iter().copied().collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolling_window_replaces_signal_with_silence_and_clears_gaps() {
        let mut analyzer = Analyzer::new(100);
        for i in 0..10 {
            analyzer.push([i as f32, -(i as f32)]);
        }
        assert_eq!(
            analyzer.display().unwrap().samples,
            (5..10).map(|i| [i as f32, -(i as f32)]).collect::<Vec<_>>()
        );
        assert!(analyzer.display().is_none());
        for _ in 0..5 {
            analyzer.push([0.0; 2]);
        }
        assert_eq!(analyzer.display().unwrap().samples, vec![[0.0; 2]; 5]);
        analyzer.clear();
        assert!(analyzer.display().is_none());
        analyzer.push([0.2, -0.1]);
        assert_eq!(analyzer.display().unwrap().samples, vec![[0.2, -0.1]]);
    }
}
