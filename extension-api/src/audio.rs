use std::{
    cell::Cell,
    sync::{Arc, Mutex},
};

/// An audio bus in a project's graph. Track order and live plugin instance IDs can change.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Endpoint {
    pub track_id: String,
    pub node_id: Option<String>,
    pub direction: Direction,
    pub bus: u32,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Direction {
    Input,
    Output,
}

pub struct Source {
    pub endpoint: Endpoint,
    pub label: String,
}

pub struct AudioPane<'a> {
    pub sources: &'a [Source],
    /// The DLL may change the selection to an index in `sources` or clear it.
    pub selected: &'a Cell<Option<usize>>,
    pub waveform: Option<Waveform<'a>>,
    pub spectrum: Option<Spectrum<'a>>,
    pub lissajous: Option<Lissajous<'a>>,
    pub spectrogram: Option<Spectrogram<'a>>,
    /// The distinct pitches of the MIDI notes in the selected source's track, low to high.
    pub pitches: &'a [u8],
}

pub struct Waveform<'a> {
    /// Realtime sample clock shared by observations in the same audio session.
    pub first_sample: u64,
    pub samples: &'a [[f32; 2]],
    /// Horizontal phase correction, in samples.
    pub shift_samples: f64,
}

pub struct WaveformFrame {
    pub samples: Vec<[f32; 2]>,
    pub note: u8,
    pub sample_rate: u32,
    pub shift_samples: f64,
    pub first_sample: u64,
}

impl WaveformFrame {
    pub fn view(&self) -> Waveform<'_> {
        Waveform {
            first_sample: self.first_sample,
            samples: &self.samples,
            shift_samples: self.shift_samples,
        }
    }
}

/// The latest window of the selected source, as dBFS per FFT bin.
pub struct Spectrum<'a> {
    /// Stereo levels of bins 0 to N/2 of an N-point FFT; the floor is -100 dBFS.
    pub bins: &'a [[f32; 2]],
    pub sample_rate: u32,
}

pub struct SpectrumFrame {
    pub bins: Vec<[f32; 2]>,
    pub sample_rate: u32,
}

/// Two spectra computed from the same interval of the audio sample clock.
pub struct SpectrumPair {
    pub pre: SpectrumFrame,
    pub post: SpectrumFrame,
}

pub struct AudioComparison<'a> {
    pub sources: &'a [Source],
    pub selected: &'a Cell<[Option<usize>; 2]>,
    pub frame: Option<&'a ComparisonFrame>,
}

/// Data from aligned pre/post taps, with both analyzers ending at the same sample.
pub struct ComparisonFrame {
    pub spectra: Option<SpectrumPair>,
    pub lissajous: [LissajousFrame; 2],
    /// Pre/post stereo peaks in dBFS, oldest first, one pair per 1/60 s.
    pub gain: Vec<[f32; 2]>,
}

/// Five seconds of gain comparison at 60 columns per second.
pub const GAIN_COLUMNS: usize = 300;

impl SpectrumFrame {
    pub fn view(&self) -> Spectrum<'_> {
        Spectrum {
            bins: &self.bins,
            sample_rate: self.sample_rate,
        }
    }
}

/// The latest FFT result shared by a scope worker and its views.
#[derive(Clone, Default)]
pub struct SpectrumFeed(Arc<Mutex<Option<Arc<SpectrumFrame>>>>);

impl SpectrumFeed {
    pub fn latest(&self) -> Option<Arc<SpectrumFrame>> {
        self.0.try_lock().ok()?.clone()
    }

    pub fn publish(&self, frame: Option<Arc<SpectrumFrame>>) {
        *self.0.lock().unwrap() = frame;
    }
}

/// The last 50 ms (at most 4096 samples) of the selected source, oldest first.
pub struct Lissajous<'a> {
    pub samples: &'a [[f32; 2]],
}

pub struct LissajousFrame {
    pub samples: Vec<[f32; 2]>,
}

/// The last 5 s of spectra of the selected source, one column per 1/60 s, oldest first.
pub struct Spectrogram<'a> {
    /// Each column as [`Spectrum::bins`], or `None` where no full window was ready.
    pub columns: &'a [Option<&'a [[f32; 2]]>],
    /// How many columns the source has had; the last of `columns` is this one. The
    /// difference from an earlier frame's is how many columns are new.
    pub newest: u64,
    pub sample_rate: u32,
}

pub struct SpectrogramFrame {
    pub columns: Vec<Option<Arc<SpectrumFrame>>>,
    pub newest: u64,
    pub sample_rate: u32,
}

impl SpectrogramFrame {
    pub fn bins(&self) -> Vec<Option<&[[f32; 2]]>> {
        self.columns
            .iter()
            .map(|column| column.as_ref().map(|column| &column.bins[..]))
            .collect()
    }

    pub fn view<'a>(&self, columns: &'a [Option<&'a [[f32; 2]]>]) -> Spectrogram<'a> {
        Spectrogram {
            columns,
            newest: self.newest,
            sample_rate: self.sample_rate,
        }
    }
}
