//! The breakbeat snippet's buffers read into rows: the drum phrase, its render cut into
//! slices, the phrase the slices play in their new order, and the result.
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use std::{collections::HashMap, io::Cursor, sync::Arc};

const DRUM_MID: &str = "drum.mid";
const DRUM_WAV: &str = "drum.wav";
const DRY_WAV: &str = "drum-dry.wav";
const SLICE_PREFIX: &str = "slice-";
const CHOP_MID: &str = "chop.mid";
const CHOP_SFZ: &str = "chop.sfz";
const RESULT_WAV: &str = "result.wav";
/// The names of the effects the render goes through, in order, as a JSON array of strings.
const EFFECTS_JSON: &str = "effects.json";
/// What the rows and the buttons ask for, as the script's `repl.buffers.onBrowse` handler gets it.
pub(super) const KIT: &str = "kit";
/// The last of the effects.
pub(super) const EFFECT: &str = "effect";
pub(super) const PATTERN: &str = "pattern";
pub(super) const ARRANGE: &str = "arrange";
pub(super) const DRY: &str = "dry";

/// Asks for another effect in place of number `index`, or for one more at the count of them.
pub(super) fn effect(index: usize) -> String {
    format!("effect:{index}")
}

/// Asks to take the effect number `index` out.
pub(super) fn effect_off(index: usize) -> String {
    format!("effect-off:{index}")
}

/// Columns of a waveform's peaks.
const BINS: usize = 600;

pub(super) struct Note {
    pub start: f64,
    pub end: f64,
    pub key: u8,
    /// The slice the note plays or falls in, for its color.
    pub slice: Option<usize>,
}

pub(super) struct Slice {
    pub name: String,
    pub start: f64,
    pub seconds: f64,
}

pub(super) enum Kind {
    Roll(Vec<Note>),
    /// Each column's lowest and highest sample, and where each slice starts.
    Wave {
        peaks: Vec<[f32; 2]>,
        boundaries: Vec<f64>,
    },
    Slices(Vec<Slice>),
}

/// Each row's place, top to bottom.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Slot {
    Drum,
    Render,
    /// The drum phrase without the effects, made only when asked for.
    Dry,
    Slices,
    Chop,
    Result,
}

pub(super) const SLOTS: [Slot; 6] = [
    Slot::Drum,
    Slot::Render,
    Slot::Dry,
    Slot::Slices,
    Slot::Chop,
    Slot::Result,
];

impl Slot {
    /// The buffer's name, shown on the row; `None` for the slices.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Slot::Drum => Some(DRUM_MID),
            Slot::Render => Some(DRUM_WAV),
            Slot::Dry => Some(DRY_WAV),
            Slot::Slices => None,
            Slot::Chop => Some(CHOP_MID),
            Slot::Result => Some(RESULT_WAV),
        }
    }
}

pub(super) struct Row {
    pub slot: Slot,
    /// The buffers the row is read from.
    pub sources: Vec<String>,
    /// The WAV buffer a click on the row previews.
    pub preview: Option<&'static str>,
    /// What a right click on the row asks the script to browse for: the drum kit the
    /// phrase is rendered with, or the effect the render goes through.
    pub browse: Option<&'static str>,
    pub seconds: f64,
    pub kind: Kind,
}

pub(super) struct Model {
    pub generation: u64,
    pub rows: Vec<Row>,
    /// The effects by name, in the order the render goes through them.
    pub effects: Vec<String>,
    /// The longest row: every row is drawn on this one time scale.
    pub seconds: f64,
}

struct Audio {
    seconds: f64,
    peaks: Vec<[f32; 2]>,
}

fn audio(bytes: &[u8]) -> Option<Audio> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes)).ok()?;
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>().ok()?,
        hound::SampleFormat::Int => {
            let scale = (1_i64 << (spec.bits_per_sample - 1)) as f32;
            let samples = reader.samples::<i32>().map(|s| s.map(|s| s as f32 / scale));
            samples.collect::<Result<_, _>>().ok()?
        }
    };
    let channels = usize::from(spec.channels.max(1));
    let frames = samples.len() / channels;
    let mut peaks = vec![[0.0_f32; 2]; if frames == 0 { 0 } else { BINS }];
    for (frame, values) in samples.chunks_exact(channels).enumerate() {
        let peak = &mut peaks[frame * BINS / frames];
        for &value in values {
            peak[0] = peak[0].min(value);
            peak[1] = peak[1].max(value);
        }
    }
    Some(Audio {
        seconds: frames as f64 / f64::from(spec.sample_rate.max(1)),
        peaks,
    })
}

/// The notes of an SMF in seconds, and the seconds of its last event.
fn notes(bytes: &[u8]) -> Option<(Vec<Note>, f64)> {
    let smf = Smf::parse(bytes).ok()?;
    let Timing::Metrical(division) = smf.header.timing else {
        return None;
    };
    let division = f64::from(u16::from(division));
    let mut tempos = Vec::new();
    // (tick, key, on) of every note event, from every track.
    let mut events = Vec::new();
    let mut last = 0_u64;
    for track in &smf.tracks {
        let mut tick = 0_u64;
        for event in track {
            tick += u64::from(u32::from(event.delta));
            last = last.max(tick);
            match event.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(t)) => tempos.push((tick, u32::from(t))),
                TrackEventKind::Midi { message, .. } => match message {
                    MidiMessage::NoteOn { key, vel } => {
                        events.push((tick, u8::from(key), u8::from(vel) > 0))
                    }
                    MidiMessage::NoteOff { key, .. } => events.push((tick, u8::from(key), false)),
                    _ => {}
                },
                _ => {}
            }
        }
    }
    tempos.sort_by_key(|&(tick, _)| tick);
    let seconds = |tick: u64| {
        let (mut at, mut tempo, mut total) = (0_u64, 500_000_f64, 0.0);
        for &(change, next) in tempos.iter().take_while(|&&(change, _)| change <= tick) {
            total += (change - at) as f64 / division * tempo / 1e6;
            (at, tempo) = (change, f64::from(next));
        }
        total + (tick - at) as f64 / division * tempo / 1e6
    };
    // Note Offs before Note Ons at the same tick, so a repeated key ends before it starts again.
    events.sort_by_key(|&(tick, _, on)| (tick, on));
    let mut sounding: HashMap<u8, u64> = HashMap::new();
    let mut notes = Vec::new();
    for (tick, key, on) in events {
        if let Some(start) = sounding.remove(&key) {
            notes.push((start, tick, key));
        }
        if on {
            sounding.insert(key, tick);
        }
    }
    notes.extend(sounding.into_iter().map(|(key, start)| (start, last, key)));
    notes.sort_unstable();
    let notes = notes.into_iter().map(|(start, end, key)| Note {
        start: seconds(start),
        end: seconds(end),
        key,
        slice: None,
    });
    Some((notes.collect(), seconds(last)))
}

/// The slice each key of the sfz plays: `key=` of each region with a `sample=` among `slices`.
fn keys(sfz: &[u8], slices: &[Slice]) -> HashMap<u8, usize> {
    let text = String::from_utf8_lossy(sfz);
    let regions = text.split("<region>").skip(1);
    regions
        .filter_map(|region| {
            let value = |opcode: &str| {
                let mut words = region.split_whitespace();
                words.find_map(|word| word.strip_prefix(opcode)?.strip_prefix('='))
            };
            let slice = slices
                .iter()
                .position(|s| Some(s.name.as_str()) == value("sample"))?;
            Some((value("key")?.parse().ok()?, slice))
        })
        .collect()
}

pub(super) fn read(generation: u64, buffers: &[(String, Arc<Vec<u8>>)]) -> Model {
    let find = |name: &str| buffers.iter().find(|(n, _)| n == name).map(|(_, b)| &b[..]);
    let drum = find(DRUM_WAV).and_then(audio);
    let mut slices: Vec<Slice> = buffers
        .iter()
        .filter(|(name, _)| name.starts_with(SLICE_PREFIX) && name.ends_with(".wav"))
        .filter_map(|(name, bytes)| {
            let seconds = audio(bytes)?.seconds;
            Some(Slice {
                name: name.clone(),
                start: 0.0,
                seconds,
            })
        })
        .collect();
    // The slices run back to back to the end of the drum render.
    let total: f64 = slices.iter().map(|s| s.seconds).sum();
    let mut start = drum.as_ref().map_or(0.0, |d| (d.seconds - total).max(0.0));
    for slice in &mut slices {
        slice.start = start;
        start += slice.seconds;
    }
    let slice_at = |time: f64| slices.iter().rposition(|s| s.start <= time + 1e-6);
    let keys = find(CHOP_SFZ)
        .map(|sfz| keys(sfz, &slices))
        .unwrap_or_default();
    let roll = |slot: Slot, preview, browse, slice: &dyn Fn(&Note) -> Option<usize>| {
        let name = slot.label()?;
        let (mut notes, seconds) = notes(find(name)?)?;
        for note in &mut notes {
            note.slice = slice(note);
        }
        Some(Row {
            slot,
            sources: vec![name.to_owned()],
            preview,
            browse,
            seconds,
            kind: Kind::Roll(notes),
        })
    };
    let wave = |slot: Slot, audio: Option<Audio>, browse, boundaries| {
        let name = slot.label()?;
        audio.map(|audio| Row {
            slot,
            sources: vec![name.to_owned()],
            preview: Some(name),
            browse,
            seconds: audio.seconds,
            kind: Kind::Wave {
                peaks: audio.peaks,
                boundaries,
            },
        })
    };
    let boundaries = slices.iter().map(|s| s.start).collect();
    let mut rows = vec![
        roll(Slot::Drum, Some(DRUM_WAV), Some(KIT), &|note: &Note| {
            slice_at(note.start)
        }),
        wave(Slot::Render, drum, Some(EFFECT), boundaries),
        wave(Slot::Dry, find(DRY_WAV).and_then(audio), None, vec![]),
    ];
    if !slices.is_empty() {
        rows.push(Some(Row {
            slot: Slot::Slices,
            sources: slices.iter().map(|s| s.name.clone()).collect(),
            preview: None,
            browse: None,
            seconds: start,
            kind: Kind::Slices(slices),
        }));
    }
    rows.push(roll(Slot::Chop, Some(RESULT_WAV), None, &|note: &Note| {
        keys.get(&note.key).copied()
    }));
    let result = find(RESULT_WAV).and_then(audio);
    rows.push(wave(Slot::Result, result, None, vec![]));
    let rows: Vec<Row> = rows.into_iter().flatten().collect();
    let seconds = rows.iter().map(|row| row.seconds).fold(0.0, f64::max);
    let effects = find(EFFECTS_JSON).and_then(|names| serde_json::from_slice(names).ok());
    Model {
        generation,
        rows,
        effects: effects.unwrap_or_default(),
        seconds,
    }
}
