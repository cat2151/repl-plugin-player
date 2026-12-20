//! The edit core of the step sequencer pane: measures and 16th-note steps as ticks of one
//! MIDI clip, which pitches are rows, what each cell shows, and the edits as UMP events to
//! remove and add. Nothing here takes a screen row, a key or a pixel, so keys, the mouse and
//! the JS API all reach the same edits. [`pane_model`] holds each pane's state over the
//! timeline as `repl.stepSequencer` and the GUI read it.
mod cursor;
mod edit;
mod harmony;
pub mod pane_model;
mod time;
mod ump;

pub use cursor::{black, initial_pitch, move_row, name, nearest, octave, MIDDLE_C};
pub use edit::{draw, resize, resize_to, toggle, Edit, Length, Toggled};
pub use harmony::{layout, listed, Chord, Harmony, Key, Layout, PitchClasses, Set};
pub use time::{Clip, Grid, Measure, Signature};
pub use ump::{cells, notes, Cell, Event, Note, VELOCITY};

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The measure is not wholly inside the clip.
    OutsideClip {
        measure: u32,
    },
    InvalidMeasure,
    InvalidStep,
    InvalidPitch,
    /// The edit would re-pair Note On / Note Off of off-grid notes that already overlap.
    Overlap,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutsideClip { measure } => write!(f, "Measure {measure} is outside the clip"),
            Self::InvalidMeasure => f.write_str("Invalid measure"),
            Self::InvalidStep => f.write_str("Invalid step"),
            Self::InvalidPitch => f.write_str("Invalid note"),
            Self::Overlap => f.write_str("Overlaps another note of the same pitch"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests;
