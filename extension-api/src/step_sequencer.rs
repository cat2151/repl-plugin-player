//! What the app gives the step sequencer pane each frame, and what the pane asks for.
//! The app holds the pane's state and makes its edits; the pane draws the grid and turns
//! the mouse into [`Action`]s.
use crate::clips::Track;
use eframe::egui;
use std::cell::Cell as Shared;

/// What one step of one pitch shows. `aligned` is false for a note whose start or end is
/// off the step grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Empty,
    Head { aligned: bool },
    Continuation { aligned: bool },
}

/// One pitch of the shown measure.
pub struct Row {
    pub pitch: u8,
    /// The English note name, middle C being `C4`, or `42 name` for a pitch a script named.
    pub label: String,
    pub black: bool,
    /// By step.
    pub cells: Vec<Cell>,
    /// By step: the cell is outside the step's harmony.
    pub outside: Vec<bool>,
    /// By step: a note of this pitch ends inside the step.
    pub ends: Vec<bool>,
}

/// Which pitches are rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowSet {
    Chromatic,
    Scale,
    Penta,
    Chord,
}

impl RowSet {
    pub const ALL: [Self; 4] = [Self::Chromatic, Self::Scale, Self::Penta, Self::Chord];

    pub fn label(self) -> &'static str {
        match self {
            Self::Chromatic => "Chromatic",
            Self::Scale => "Scale",
            Self::Penta => "Penta",
            Self::Chord => "Chord",
        }
    }
}

/// The shown measure's grid.
pub struct Grid {
    /// Highest pitch first.
    pub rows: Vec<Row>,
    pub steps: usize,
    /// The pitch class each octave of rows starts from.
    pub tonic: Option<u8>,
    /// The cursor's pitch and step.
    pub cursor: (u8, usize),
    /// The step the playhead is in.
    pub playing: Option<usize>,
    /// The rows of the clip's highest and lowest notes, top first.
    pub spread: Option<(usize, usize)>,
}

/// A mouse drag on the grid, shown until it is released.
#[derive(Clone, Debug, PartialEq)]
pub enum Gesture {
    /// The cells the pointer passed, in order.
    Draw(Vec<(u8, usize)>),
    /// The end of the note of `pitch` covering `step` moves to the end of `to`.
    Resize { pitch: u8, step: usize, to: usize },
}

/// What the pane asks the app to do; steps count from 0.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Move the cursor to the cell and place or remove a note there.
    Click {
        pitch: u8,
        step: usize,
    },
    /// Sound `pitch` without editing.
    Listen(u8),
    /// A finished [`Gesture`], as one edit.
    Gesture(Gesture),
    Page {
        next: bool,
    },
    /// Move the loop's first (`end` false) or last measure.
    Boundary {
        end: bool,
        delta: i32,
    },
    Loop,
    Solo,
    Rows(RowSet),
    Zoom(f32),
}

/// The key of each control, for its hover text.
pub struct Keys<'a> {
    pub previous: &'a str,
    pub next: &'a str,
    pub first: &'a str,
    pub last: &'a str,
    pub looping: &'a str,
    pub solo: &'a str,
    pub rows: &'a str,
}

pub struct StepSequencerPane<'a> {
    pub tracks: &'a [Track],
    /// The DLL may change the selection to an index in `tracks` or clear it.
    pub selected: &'a Shared<Option<usize>>,
    /// `None` when the measure has no grid; `error` says why.
    pub grid: Option<&'a Grid>,
    /// The shown measure, 1 being the timeline's first.
    pub measure: u32,
    /// Whether a clip holds the measure before and the one after `measure`.
    pub previous_page: bool,
    pub next_page: bool,
    /// The loop's first and last measures.
    pub first: u32,
    pub last: u32,
    pub looping: bool,
    pub solo: bool,
    /// `None` while a script lists the rows.
    pub rows: Option<RowSet>,
    /// Row height over the default.
    pub zoom: f32,
    pub error: Option<&'a str>,
    /// The id the pane's focus is on; the app sends the pane's keys while it has focus.
    pub focus: egui::Id,
    pub keys: &'a Keys<'a>,
    /// The drag in progress; the DLL starts, updates and ends it, the app may drop it.
    pub gesture: &'a Shared<Option<Gesture>>,
    /// The DLL adds its actions of this frame.
    pub actions: &'a Shared<Vec<Action>>,
}
