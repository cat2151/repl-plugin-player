use std::cell::Cell;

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

/// The latest window of the selected source, as dBFS per FFT bin.
pub struct Spectrum<'a> {
    /// Stereo levels of bins 0 to N/2 of an N-point FFT; the floor is -100 dBFS.
    pub bins: &'a [[f32; 2]],
    pub sample_rate: u32,
}

/// The last 50 ms (at most 4096 samples) of the selected source, oldest first.
pub struct Lissajous<'a> {
    pub samples: &'a [[f32; 2]],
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
