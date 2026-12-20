//! Which pitches are rows: the key's scale, its pentatonic or the chord at each step.
use crate::{
    time::Measure,
    ump::{Cell, Note},
};

/// A set of the twelve pitch classes, C = bit 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PitchClasses(u16);

impl PitchClasses {
    pub const ALL: Self = Self(0xfff);

    pub fn of(pitches: impl IntoIterator<Item = u8>) -> Self {
        Self(pitches.into_iter().fold(0, |bits, p| bits | 1 << (p % 12)))
    }

    /// `steps` semitones above `tonic`.
    pub fn on(tonic: u8, steps: &[u8]) -> Self {
        Self::of(steps.iter().map(|s| tonic % 12 + s))
    }

    /// Whether the pitch class of `pitch` (any octave) is in the set.
    pub fn contains(self, pitch: u8) -> bool {
        self.0 & 1 << (pitch % 12) != 0
    }

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// Which pitches a harmony offers, from all twelve down to the chord tones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Set {
    Chromatic,
    Scale,
    Penta,
    #[default]
    Chord,
}

impl Set {
    pub const ALL: [Self; 4] = [Self::Chromatic, Self::Scale, Self::Penta, Self::Chord];

    /// Chromatic, Scale, Penta, Chord, then Chromatic again.
    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|&s| s == self).unwrap();
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

/// Major, or natural minor. The default is C major.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Key {
    /// Pitch class 0..12.
    pub tonic: u8,
    pub minor: bool,
}

/// A chord taking effect at a timeline beat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chord {
    pub beat: f64,
    pub pitches: PitchClasses,
}

/// UAPMD keeps no key or chord, so the app hands them in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Harmony {
    pub key: Key,
    pub chords: Vec<Chord>,
}

impl Harmony {
    pub fn scale(&self) -> PitchClasses {
        let steps: &[u8] = if self.key.minor {
            &[0, 2, 3, 5, 7, 8, 10]
        } else {
            &[0, 2, 4, 5, 7, 9, 11]
        };
        PitchClasses::on(self.key.tonic, steps)
    }

    pub fn pentatonic(&self) -> PitchClasses {
        let steps: &[u8] = if self.key.minor {
            &[0, 3, 5, 7, 10]
        } else {
            &[0, 2, 4, 7, 9]
        };
        PitchClasses::on(self.key.tonic, steps)
    }

    /// The last chord at or before `beat`.
    pub fn chord(&self, beat: f64) -> Option<PitchClasses> {
        self.chords
            .iter()
            .filter(|c| c.beat <= beat + 1e-6 && !c.pitches.is_empty())
            .max_by(|a, b| a.beat.total_cmp(&b.beat))
            .map(|c| c.pitches)
    }

    /// The pitches `set` offers at `beat`; without a chord, Chord offers the pentatonic.
    pub fn pitches(&self, set: Set, beat: f64) -> PitchClasses {
        match set {
            Set::Chromatic => PitchClasses::ALL,
            Set::Scale => self.scale(),
            Set::Penta => self.pentatonic(),
            Set::Chord => self.chord(beat).unwrap_or_else(|| self.pentatonic()),
        }
    }
}

/// Rows (pitches, highest first) and, per step of the measure, the pitches its harmony offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub rows: Vec<u8>,
    pub columns: Vec<PitchClasses>,
    /// The key's tonic: each octave of rows is divided below this pitch class. `None` for
    /// listed rows, which are sounds rather than a scale.
    pub tonic: Option<u8>,
}

impl Layout {
    /// Whether an empty cell is darkened as outside its step's harmony. Cells holding a note
    /// are never darkened.
    pub fn outside(&self, pitch: u8, step: usize, cell: Cell) -> bool {
        cell == Cell::Empty && self.columns.get(step).is_some_and(|c| !c.contains(pitch))
    }
}

/// Every pitch any step of the measure offers, in all octaves, and every pitch already
/// sounding in it. Rows do not change per column, so moving across the measure keeps them.
pub fn layout(measure: &Measure, notes: &[Note], harmony: &Harmony, set: Set) -> Layout {
    let columns: Vec<_> = (0..measure.len())
        .map(|step| harmony.pitches(set, measure.beat(step)))
        .collect();
    let offered = columns
        .iter()
        .fold(PitchClasses::default(), |all, &c| all.union(c));
    let placed: Vec<u8> = notes
        .iter()
        .filter(|n| n.start < measure.end && n.end.max(n.start + 1) > measure.start)
        .map(|n| n.pitch)
        .collect();
    Layout {
        rows: (0..=127)
            .rev()
            .filter(|&p| offered.contains(p) || placed.contains(&p))
            .collect(),
        columns,
        tonic: Some(harmony.key.tonic % 12),
    }
}

/// The `listed` pitches and every pitch `notes` hold, in any measure, so paging keeps the
/// rows. No cell is outside a harmony.
pub fn listed(measure: &Measure, notes: &[Note], listed: impl Fn(u8) -> bool) -> Layout {
    Layout {
        rows: (0..=127)
            .rev()
            .filter(|&p| listed(p) || notes.iter().any(|n| n.pitch == p))
            .collect(),
        columns: vec![PitchClasses::ALL; measure.len()],
        tonic: None,
    }
}
