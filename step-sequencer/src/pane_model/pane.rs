//! What one step sequencer pane remembers between calls, and the grid it shows.
use super::context::{Clip, Context};
use crate as seq;
use serde_json::Value;
use std::{collections::BTreeMap, rc::Rc};

pub struct Pane {
    pub track_id: Option<String>,
    /// The shown measure, 1 being the timeline's first.
    pub measure: u32,
    /// The cursor's pitch; `None` until the grid is first shown.
    pub pitch: Option<u8>,
    pub step: usize,
    pub set: seq::Set,
    /// The rows a script listed for the track in place of `set`'s.
    pub names: Option<Rc<Names>>,
    pub zoom: f64,
    /// The loop's first and last measures.
    pub a: u32,
    pub b: u32,
    pub looping: bool,
    /// Whether the loop sounds the pane's track alone.
    pub solo: bool,
    /// The transport loop this pane set, in samples.
    pub owned_loop: Option<(i64, i64)>,
    /// The track this pane soloed.
    pub soloed: Option<String>,
    pub error: Option<String>,
    pub harmony: Harmony,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            track_id: None,
            measure: 1,
            pitch: None,
            step: 0,
            set: seq::Set::default(),
            names: None,
            zoom: 1.0,
            a: 1,
            b: 1,
            looping: false,
            // The original's loop plays the edited track alone until Solo is turned off.
            solo: true,
            owned_loop: None,
            soloed: None,
            error: None,
            harmony: Harmony::default(),
        }
    }
}

/// Listed pitches with the name of each, empty when it has none.
pub type Names = BTreeMap<u8, String>;

/// `[[pitch, name|null], ...]`; an empty list is none.
pub fn names(value: &Value) -> Result<Option<Rc<Names>>, String> {
    let entry = |entry: &Value| {
        let pitch = entry[0].as_u64().filter(|p| *p <= 127)? as u8;
        match &entry[1] {
            Value::Null => Some((pitch, String::new())),
            name => Some((pitch, name.as_str()?.trim().to_owned())),
        }
    };
    let names: Names = (value.as_array())
        .and_then(|list| list.iter().map(entry).collect())
        .ok_or("notes: [[pitch 0..127, name], ...]")?;
    Ok((!names.is_empty()).then(|| Rc::new(names)))
}

/// The key and the chords JS handed in, chords placed by measure and beat.
#[derive(Default)]
pub struct Harmony {
    key: seq::Key,
    chords: Vec<(u32, f64, seq::PitchClasses)>,
}

impl Harmony {
    /// `{key:'C'|'F#'|'Bb'|0..11, scale:'major'|'minor', chords:[{measure, beat?, chord}]}`;
    /// `beat` counts quarter notes from the measure's start.
    pub fn parse(value: &Value) -> Result<Self, String> {
        let tonic = match &value["key"] {
            Value::Null => 0,
            Value::String(name) => pitch_class(name)?,
            Value::Number(n) => n.as_u64().filter(|n| *n < 12).ok_or("harmony.key: 0..11")? as u8,
            _ => return Err("harmony.key: a note name or 0..11".into()),
        };
        let minor = match value["scale"].as_str() {
            None | Some("major") => false,
            Some("minor") => true,
            Some(other) => return Err(format!("harmony.scale: major or minor, not {other}")),
        };
        let mut chords = Vec::new();
        for chord in value["chords"].as_array().into_iter().flatten() {
            let measure = chord["measure"]
                .as_u64()
                .filter(|m| *m >= 1)
                .ok_or("harmony.chords[].measure: 1 or more")? as u32;
            let beat = chord["beat"].as_f64().unwrap_or(0.0).max(0.0);
            let name = chord["chord"]
                .as_str()
                .ok_or("harmony.chords[].chord: a chord name")?;
            let pitches = cmrt_chord::note_progression(name)
                .map(|notes| seq::PitchClasses::of(notes.into_iter().flatten()))
                .ok()
                .filter(|p| !p.is_empty())
                .ok_or_else(|| format!("harmony: {name} has no notes"))?;
            chords.push((measure, beat, pitches));
        }
        Ok(Self {
            key: seq::Key { tonic, minor },
            chords,
        })
    }

    pub fn on(&self, grid: &seq::Grid) -> seq::Harmony {
        seq::Harmony {
            key: self.key,
            chords: self
                .chords
                .iter()
                .map(|&(measure, beat, pitches)| seq::Chord {
                    beat: grid.start_beat(measure) + beat,
                    pitches,
                })
                .collect(),
        }
    }
}

fn pitch_class(name: &str) -> Result<u8, String> {
    let mut chars = name.trim().chars();
    let base: i32 = match chars.next().map(|c| c.to_ascii_uppercase()) {
        Some('C') => 0,
        Some('D') => 2,
        Some('E') => 4,
        Some('F') => 5,
        Some('G') => 7,
        Some('A') => 9,
        Some('B') => 11,
        _ => return Err(format!("harmony.key: {name} is not a note name")),
    };
    let accidental: i32 = chars
        .map(|c| match c {
            '#' | '+' => Ok(1),
            'b' | '-' => Ok(-1),
            _ => Err(format!("harmony.key: {name} is not a note name")),
        })
        .sum::<Result<_, _>>()?;
    Ok((base + accidental).rem_euclid(12) as u8)
}

/// The grid of the shown measure.
pub struct Shown<'a> {
    pub clip: &'a Clip,
    pub measure: seq::Measure,
    pub notes: Vec<seq::Note>,
    pub layout: seq::Layout,
    pub names: Option<Rc<Names>>,
}

impl Shown<'_> {
    /// `42 name` for a listed pitch with a name, or its note name.
    pub fn label(&self, pitch: u8) -> String {
        match self.names.as_ref().and_then(|names| names.get(&pitch)) {
            Some(name) if !name.is_empty() => format!("{pitch} {name}"),
            _ => seq::name(pitch),
        }
    }
}

impl Pane {
    /// The shown grid, with the cursor kept on a shown row and step: the first show puts
    /// it in the middle of the clip's notes (or on C4).
    pub fn shown<'a>(&mut self, context: &'a Context) -> Result<Shown<'a>, String> {
        let (clip, measure) = context.target(self.measure)?;
        let notes = seq::notes(&clip.events);
        let layout = match &self.names {
            Some(names) => seq::listed(&measure, &notes, |pitch| names.contains_key(&pitch)),
            None => seq::layout(&measure, &notes, &self.harmony.on(&clip.grid), self.set),
        };
        self.pitch = match self.pitch {
            None => seq::initial_pitch(&layout.rows, &notes),
            Some(pitch) => seq::nearest(&layout.rows, pitch).or(Some(pitch)),
        };
        self.step = self.step.min(measure.len().saturating_sub(1));
        Ok(Shown {
            clip,
            measure,
            notes,
            layout,
            names: self.names.clone(),
        })
    }

    /// Listed rows are of the sounds on one track, so another track drops them.
    pub fn follow(&mut self, track_id: &str) {
        if self.track_id.as_deref() != Some(track_id) {
            self.track_id = Some(track_id.to_owned());
            self.names = None;
        }
    }

    pub fn cursor(&self) -> u8 {
        self.pitch.unwrap_or(seq::MIDDLE_C)
    }
}

pub fn set_named(name: &str) -> Option<seq::Set> {
    seq::Set::ALL.into_iter().find(|&set| set_name(set) == name)
}

pub fn set_name(set: seq::Set) -> &'static str {
    match set {
        seq::Set::Chromatic => "chromatic",
        seq::Set::Scale => "scale",
        seq::Set::Penta => "penta",
        seq::Set::Chord => "chord",
    }
}
