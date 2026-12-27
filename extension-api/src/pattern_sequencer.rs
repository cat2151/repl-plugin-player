//! What the app gives the Pattern Sequencer pane each frame, and what the pane asks for. The
//! app holds the pattern and the pane's state; the pane draws every measure of the pattern
//! side by side as one grid and turns the mouse into [`Action`]s.
use crate::step_sequencer::{Gesture, Grid, RowSet};
use eframe::egui;
use std::cell::Cell;

/// What the pane asks the app to do; steps count from the pattern's first.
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
    Rows(RowSet),
    Zoom(f32),
}

pub struct PatternSequencerPane<'a> {
    /// The shown pattern's grid; `None` while no pattern is shown.
    pub grid: Option<&'a Grid>,
    /// The first step of each measure, in order.
    pub bars: &'a [usize],
    /// The name of the track the pattern sounds on.
    pub track: &'a str,
    pub pattern: &'a str,
    pub rows: RowSet,
    /// Row height over the default.
    pub zoom: f32,
    /// The id the pane's focus is on; the app sends the pane's keys while it has focus.
    pub focus: egui::Id,
    /// The drag in progress; the DLL starts, updates and ends it, the app may drop it.
    pub gesture: &'a Cell<Option<Gesture>>,
    /// The DLL adds its actions of this frame.
    pub actions: &'a Cell<Vec<Action>>,
}
