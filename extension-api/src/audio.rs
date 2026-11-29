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
}

pub struct Waveform<'a> {
    /// Realtime sample clock shared by observations in the same audio session.
    pub first_sample: u64,
    pub samples: &'a [[f32; 2]],
    /// Horizontal phase correction, in samples.
    pub shift_samples: f64,
}
