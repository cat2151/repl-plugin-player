use crate::{
    scope,
    scope_capture::{self, Capture, CAPACITY, GRAPH_OUTPUT},
};
use repl_extension_api::audio::{ComparisonFrame, Endpoint, SpectrumFeed};
use std::{
    cell::UnsafeCell,
    collections::HashMap,
    ffi::{c_char, c_void},
    sync::Arc,
};

mod activity;
mod bindings;
mod comparison;
pub use comparison::Pair;

enum Producer {
    Scope(UnsafeCell<ProducerState>),
    Activity(activity::Capture),
}
// SAFETY: UAPMD assigns each observed track to one processor per block and
// joins the previous batch before launching another. Each producer belongs to
// one endpoint. Scope reads the separate SPSC queue.
unsafe impl Sync for Producer {}

struct ProducerState {
    capture: Capture,
    block: Option<Block>,
}

// The MIDI source and audio endpoint can run in either order. Stage one block
// on the graph worker, then publish samples with the note at each frame.
struct Block {
    audio_at: Option<u64>,
    audio: Vec<[f32; 2]>,
    midi: Arc<MidiSource>,
}

struct MidiSource(UnsafeCell<MidiBlock>);
// SAFETY: like Producer, a source belongs to one track and is only accessed by
// that track's worker. The route snapshot retains it through each Producer.
unsafe impl Sync for MidiSource {}

struct MidiBlock {
    at: Option<u64>,
    initial_note: u8,
    last_note: u8,
    notes: Vec<u8>,
}

impl MidiSource {
    fn new() -> Self {
        Self(UnsafeCell::new(MidiBlock {
            at: None,
            initial_note: GRAPH_OUTPUT,
            last_note: GRAPH_OUTPUT,
            notes: Vec::with_capacity(CAPACITY),
        }))
    }
}

struct Subscription {
    producer: Arc<Producer>,
    scope: scope::Scope,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Input {
    pub endpoint: Endpoint,
    pub midi_node_id: Option<String>,
}

#[repr(C)]
struct Binding {
    track_id: *const c_char,
    node_id: *const c_char,
    midi_node_id: *const c_char,
    bus: u32,
    input: u32,
    activity: u32,
    capture: *const Producer,
}

#[repr(C)]
struct Callbacks {
    record: unsafe extern "C" fn(*const Producer, *const c_void, *const c_void, usize, u32, u64),
    midi: unsafe extern "C" fn(*const Producer, *const u32, usize, usize, u64),
    activity_audio: unsafe extern "C" fn(
        *const Producer,
        *const c_char,
        u32,
        u32,
        *const *const c_void,
        usize,
        usize,
        u32,
    ) -> bool,
    activity_events: unsafe extern "C" fn(*const Producer, u32, i64, *const u32, usize, usize, u32),
    finish: unsafe extern "C" fn(*const Producer, u64),
    retain: unsafe extern "C" fn(*const Producer),
    release: unsafe extern "C" fn(*const Producer),
}

type Bind = unsafe extern "C" fn(*const Binding, usize, *const Callbacks) -> bool;

pub struct GraphScopes {
    sample_rate: u32,
    bind: Bind,
    subscriptions: HashMap<Input, Subscription>,
    comparisons: HashMap<Pair, comparison::Subscription>,
    midi_sources: HashMap<(String, String), Arc<MidiSource>>,
    activity: activity::Subscriptions,
}

impl GraphScopes {
    pub fn new(library: &libloading::Library, sample_rate: u32) -> Result<Self, String> {
        let bind = *unsafe { library.get::<Bind>(b"repl_bind_graph_observers\0") }
            .map_err(|error| error.to_string())?;
        Ok(Self {
            sample_rate,
            bind,
            subscriptions: HashMap::new(),
            comparisons: HashMap::new(),
            midi_sources: HashMap::new(),
            activity: activity::Subscriptions::default(),
        })
    }

    pub fn read_activity(&mut self, graph: &mut repl_extension_api::signal_graph::Graph) {
        self.activity.read(graph);
    }

    pub fn has_subscription(&self, input: &Input) -> bool {
        self.subscriptions.contains_key(input)
    }

    pub fn display(&self, input: &Input) -> Option<Arc<scope::Display>> {
        self.subscriptions.get(input)?.scope.display()
    }

    pub fn spectrum(&self, input: &Input) -> Option<Arc<crate::spectrum::Display>> {
        self.subscriptions.get(input)?.scope.spectrum()
    }

    pub fn spectrum_feed(&self, input: &Input) -> Option<SpectrumFeed> {
        Some(self.subscriptions.get(input)?.scope.spectrum_feed())
    }

    pub fn comparison(&self, pair: &Pair) -> Option<Arc<ComparisonFrame>> {
        self.comparisons.get(pair)?.latest()
    }

    pub fn spectrogram(&self, input: &Input) -> Option<Arc<crate::spectrogram::Display>> {
        self.subscriptions.get(input)?.scope.spectrogram()
    }

    pub fn lissajous(&self, input: &Input) -> Option<Arc<crate::lissajous::Display>> {
        self.subscriptions.get(input)?.scope.lissajous()
    }

    pub fn display_pair(
        &self,
        input: &Input,
        output: &Input,
    ) -> Option<(Arc<scope::Display>, Arc<scope::Display>)> {
        let input = self.subscriptions.get(input)?.scope.history()?;
        let output = self.subscriptions.get(output)?.scope.history()?;
        for before in input {
            if let Some(after) = output.iter().find(|after| {
                after.first_sample == before.first_sample && after.note == before.note
            }) {
                return Some((before, Arc::clone(after)));
            }
        }
        None
    }
}

unsafe extern "C" fn retain(capture: *const Producer) {
    unsafe { Arc::increment_strong_count(capture) };
}

unsafe extern "C" fn release(capture: *const Producer) {
    unsafe { Arc::decrement_strong_count(capture) };
}

unsafe extern "C" fn record(
    capture: *const Producer,
    left: *const c_void,
    right: *const c_void,
    frames: usize,
    doubles: u32,
    first_sample: u64,
) {
    let Producer::Scope(state) = (unsafe { &*capture }) else {
        return;
    };
    let state = unsafe { &mut *state.get() };
    let audio = unsafe { scope_capture::planar_samples(left, right, frames, doubles != 0) };
    if let Some(block) = &mut state.block {
        block.audio_at = Some(first_sample);
        block.audio.clear();
        block.audio.extend(audio.take(CAPACITY));
    } else {
        state.capture.record_graph(audio, &[], first_sample);
    }
}

unsafe extern "C" fn midi(
    capture: *const Producer,
    events: *const u32,
    words: usize,
    frames: usize,
    first_sample: u64,
) {
    let Producer::Scope(state) = (unsafe { &*capture }) else {
        return;
    };
    let state = unsafe { &mut *state.get() };
    let Some(block) = &state.block else { return };
    let midi = unsafe { &mut *block.midi.0.get() };
    if midi.at == Some(first_sample) {
        return;
    }
    midi.at = Some(first_sample);
    midi.initial_note = midi.last_note;
    midi.notes.clear();
    let events = unsafe { scope_capture::event_words(events, words) };
    let mut last_frame = 0;
    for (frame, note) in scope_capture::note_ons(events) {
        if frame < frames.min(CAPACITY) {
            if frame >= midi.notes.len() {
                midi.notes.resize(frame + 1, 128);
            }
            midi.notes[frame] = note;
        }
        if frame >= last_frame && frame < frames {
            last_frame = frame;
            midi.last_note = note;
        }
    }
}

unsafe extern "C" fn finish(capture: *const Producer, first_sample: u64) {
    let Producer::Scope(state) = (unsafe { &*capture }) else {
        return;
    };
    let state = unsafe { &mut *state.get() };
    let Some(block) = &mut state.block else {
        return;
    };
    let audio = if block.audio_at.take() == Some(first_sample) {
        &block.audio[..]
    } else {
        &[]
    };
    let midi = unsafe { &mut *block.midi.0.get() };
    let (initial_note, notes) = if midi.at == Some(first_sample) {
        (midi.initial_note, &midi.notes[..])
    } else {
        if !audio.is_empty() {
            midi.last_note = GRAPH_OUTPUT;
        }
        (GRAPH_OUTPUT, &[][..])
    };
    state.capture.update_graph_note(initial_note);
    state
        .capture
        .record_graph(audio.iter().copied(), notes, first_sample);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope_capture::{Queue, Sample};

    fn subscription(source: &Arc<MidiSource>) -> (Producer, Arc<Queue>) {
        let queue = Queue::new();
        let producer = Producer::Scope(UnsafeCell::new(ProducerState {
            capture: Capture::new_graph(Arc::clone(&queue)),
            block: Some(Block {
                audio_at: None,
                audio: Vec::with_capacity(CAPACITY),
                midi: Arc::clone(source),
            }),
        }));
        (producer, queue)
    }

    fn stage_audio(producer: &Producer, at: u64) {
        let audio = [0.25_f32; 4];
        let ptr = audio.as_ptr().cast();
        unsafe { record(producer, ptr, ptr, audio.len(), 0, at) };
    }

    fn drain(queue: &Queue) -> Vec<Sample> {
        std::iter::from_fn(|| queue.pop()).collect()
    }

    #[test]
    fn graph_taps_share_timestamped_pitch_and_hold_it_through_note_off() {
        let source = Arc::new(MidiSource::new());
        let (dry, dry_queue) = subscription(&source);
        let (wet, wet_queue) = subscription(&source);
        let notes = [0x0020_0002, 0x2090_4564];
        stage_audio(&wet, 0);
        unsafe { midi(&dry, notes.as_ptr(), notes.len(), 4, 0) };
        stage_audio(&dry, 0);
        for producer in [&dry, &wet] {
            unsafe { finish(producer, 0) };
        }
        let first = drain(&dry_queue);
        let second = drain(&wet_queue);
        let pitches = |samples: &[Sample]| samples.iter().map(|s| s.note).collect::<Vec<_>>();
        assert_eq!(pitches(&first), [GRAPH_OUTPUT, GRAPH_OUTPUT, 69, 69]);
        assert_eq!(pitches(&first), pitches(&second));

        let (late, late_queue) = subscription(&source);
        let notes = [0x2080_4500, 0x2090_4564];
        unsafe { midi(&dry, notes.as_ptr(), notes.len(), 4, 4) };
        for producer in [&dry, &late] {
            stage_audio(producer, 4);
            unsafe { finish(producer, 4) };
        }
        assert!(drain(&dry_queue).iter().all(|s| s.epoch == first[3].epoch));
        assert_eq!(pitches(&drain(&late_queue)), [69; 4]);

        let off = [0x2080_4500];
        unsafe { midi(&dry, off.as_ptr(), off.len(), 4, 8) };
        stage_audio(&dry, 8);
        unsafe { finish(&dry, 8) };
        assert_eq!(pitches(&drain(&dry_queue)), [69; 4]);
    }
}
