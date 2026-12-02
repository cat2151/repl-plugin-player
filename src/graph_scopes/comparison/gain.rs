use repl_extension_api::audio::GAIN_COLUMNS;
use std::collections::VecDeque;

pub(super) struct History {
    columns: VecDeque<[f32; 2]>,
    peaks: [f32; 2],
    samples: u32,
    window: u32,
}

impl History {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            columns: VecDeque::with_capacity(GAIN_COLUMNS),
            peaks: [0.0; 2],
            samples: 0,
            window: (sample_rate / 60).max(1),
        }
    }

    pub fn clear(&mut self) {
        self.columns.clear();
        self.peaks = [0.0; 2];
        self.samples = 0;
    }

    pub fn push(&mut self, stereo: [[f32; 2]; 2]) {
        for (peak, channels) in self.peaks.iter_mut().zip(stereo) {
            for sample in channels.into_iter().filter(|sample| sample.is_finite()) {
                *peak = peak.max(sample.abs());
            }
        }
        self.samples += 1;
        if self.samples == self.window {
            if self.columns.len() == GAIN_COLUMNS {
                self.columns.pop_front();
            }
            self.columns
                .push_back(self.peaks.map(|peak| 20.0 * peak.log10()));
            self.peaks = [0.0; 2];
            self.samples = 0;
        }
    }

    pub fn columns(&self) -> Vec<[f32; 2]> {
        self.columns.iter().copied().collect()
    }
}
