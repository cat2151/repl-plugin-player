//! One Pattern Sequencer pane: the pattern it shows, its cursor, rows and zoom, and what an
//! action changes. Keys and the mouse reach the same [`apply`]. The grid is drawn from the
//! pattern; an edit is made against the events of the clip it is written to.
use super::{events, Sheet};
use crate::{Collection, Pattern};
use step_sequencer as seq;

/// The smallest vertical zoom; the largest depends on the pane's height.
const MIN_ZOOM: f64 = 0.5;

#[derive(Clone, Debug, PartialEq)]
pub struct Pane {
    /// `None` shows nothing.
    pub pattern: Option<u64>,
    /// The cursor's pitch; `None` until the pattern is first shown.
    pub pitch: Option<u8>,
    /// Counted across the whole pattern.
    pub step: usize,
    pub set: seq::Set,
    pub zoom: f64,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            pattern: None,
            pitch: None,
            step: 0,
            set: seq::Set::default(),
            zoom: 1.0,
        }
    }
}

/// The shown pattern as a grid.
pub struct Shown {
    pub sheet: Sheet,
    pub notes: Vec<seq::Note>,
    pub layout: seq::Layout,
}

impl Pane {
    /// Shows `pattern`; another pattern than the shown one starts its cursor afresh.
    pub fn open(&mut self, pattern: u64) {
        if self.pattern != Some(pattern) {
            (self.pattern, self.pitch, self.step) = (Some(pattern), None, 0);
        }
    }

    /// Shows nothing once the shown pattern is deleted.
    pub fn follow(&mut self, collection: &Collection) {
        if (self.pattern).is_some_and(|id| collection.pattern(id).is_none()) {
            (self.pattern, self.pitch, self.step) = (None, None, 0);
        }
    }

    pub fn cursor(&self) -> u8 {
        self.pitch.unwrap_or(seq::MIDDLE_C)
    }

    /// The grid of `pattern`, with the cursor kept on a shown row and step: the first show
    /// puts it in the middle of the pattern's notes (or on C4).
    pub fn shown(&mut self, pattern: &Pattern) -> Shown {
        let sheet = Sheet::new(pattern);
        let notes = seq::notes(&events(&pattern.events));
        let layout = seq::layout(&sheet.measure, &notes, &seq::Harmony::default(), self.set);
        self.pitch = match self.pitch {
            None => seq::initial_pitch(&layout.rows, &notes),
            Some(pitch) => seq::nearest(&layout.rows, pitch).or(Some(pitch)),
        };
        self.step = self.step.min(sheet.len().saturating_sub(1));
        Shown {
            sheet,
            notes,
            layout,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Rows down (positive) or up; steps right or left, across measures.
    Move {
        rows: isize,
        steps: isize,
    },
    Octave {
        up: bool,
    },
    Toggle,
    Resize(seq::Length),
    /// `None` steps to the next set.
    Rows(Option<seq::Set>),
    Click {
        pitch: u8,
        step: usize,
    },
    /// A row's name was clicked: sound its pitch without editing.
    Listen(u8),
    /// A drag drawing notes through the cells it passed.
    Draw(Vec<(u8, usize)>),
    /// A drag moving the end of the note of `pitch` covering `step` to the end of `to`.
    ResizeTo {
        pitch: u8,
        step: usize,
        to: usize,
    },
    /// Play from the cursor's step.
    Play,
    Stop,
    Undo,
    /// Stop the note [`Effects::listen`] sounds.
    Cancel,
    Zoom(f64),
}

impl Action {
    /// The action of the step sequencer's key `name`, as `keybinds.toml` names it in
    /// `[step_sequencer]`; `None` for the keys of pages, A, B, Loop and Solo, which this pane
    /// has not.
    pub fn key(name: &str) -> Option<Self> {
        Some(match name {
            "row-next" => Self::Move { rows: 1, steps: 0 },
            "row-prev" => Self::Move { rows: -1, steps: 0 },
            "step-next" => Self::Move { rows: 0, steps: 1 },
            "step-prev" => Self::Move { rows: 0, steps: -1 },
            "octave-up" => Self::Octave { up: true },
            "octave-down" => Self::Octave { up: false },
            "toggle" => Self::Toggle,
            "extend" => Self::Resize(seq::Length::Longer),
            "shorten" => Self::Resize(seq::Length::Shorter),
            "filter" => Self::Rows(None),
            "play" => Self::Play,
            "stop" => Self::Stop,
            "cancel" => Self::Cancel,
            "undo" => Self::Undo,
            _ => return None,
        })
    }

    /// Whether the action may change the clip, so it needs one to write to.
    pub fn edits(&self) -> bool {
        matches!(
            self,
            Self::Toggle
                | Self::Resize(_)
                | Self::Click { .. }
                | Self::Draw(_)
                | Self::ResizeTo { .. }
        )
    }
}

/// A short note of `pitch` on the group and channel placed notes take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listen {
    pub pitch: u8,
    pub group: u8,
    pub channel: u8,
}

/// What the app does after an action, in this order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effects {
    /// Indices into the clip's events to remove and events to add, with a NOOP kept at the
    /// pattern's end so removing its last note does not shorten the clip.
    pub write: Option<seq::Edit>,
    pub listen: Option<Listen>,
    pub stop_listen: bool,
    pub undo: bool,
    /// The pattern's tick to play from.
    pub play: Option<u64>,
    pub stop: bool,
}

/// Applies `action` to the pane showing `pattern`; `clip` is the events of the clip an edit
/// is written to.
pub fn apply(
    pane: &mut Pane,
    pattern: &Pattern,
    clip: &[seq::Event],
    action: Action,
) -> Result<Effects, String> {
    let mut effects = Effects::default();
    let shown = pane.shown(pattern);
    let sheet = &shown.sheet;
    let error = |e: seq::Error| e.to_string();
    match action {
        Action::Move { rows, steps } => {
            pane.pitch = seq::move_row(&shown.layout.rows, pane.cursor(), rows).or(pane.pitch);
            let last = sheet.len().saturating_sub(1);
            pane.step = pane.step.saturating_add_signed(steps).min(last);
        }
        Action::Octave { up } => {
            pane.pitch = seq::octave(&shown.layout.rows, pane.cursor(), up).or(pane.pitch);
        }
        Action::Toggle => toggle(pane, sheet, clip, &mut effects)?,
        Action::Click { pitch, step } => {
            if step >= sheet.len() {
                return Err(error(seq::Error::InvalidStep));
            }
            (pane.pitch, pane.step) = (Some(pitch), step);
            toggle(pane, sheet, clip, &mut effects)?;
        }
        Action::Resize(length) => {
            let edit = seq::resize(
                &sheet.grid,
                clip,
                &sheet.measure,
                pane.cursor(),
                pane.step,
                length,
            );
            effects.write = written(sheet, clip, edit.map_err(error)?);
        }
        Action::ResizeTo { pitch, step, to } => {
            let edit = seq::resize_to(&sheet.grid, clip, &sheet.measure, pitch, step, to);
            effects.write = written(sheet, clip, edit.map_err(error)?);
            (pane.pitch, pane.step) = (Some(pitch), to);
        }
        Action::Draw(points) => {
            let rows = &shown.layout.rows;
            let edit = seq::draw(&sheet.grid, clip, &sheet.measure, rows, &points);
            effects.write = written(sheet, clip, edit.map_err(error)?);
            if let Some(&(pitch, step)) = points.last() {
                (pane.pitch, pane.step) = (Some(pitch), step);
            }
        }
        Action::Listen(pitch) => {
            pane.pitch = Some(pitch);
            effects.listen = Some(listen(clip, pitch));
        }
        Action::Rows(set) => {
            pane.set = set.unwrap_or(pane.set.next());
            // Re-showing puts the cursor on the nearest row, the lower one on a tie.
            pane.shown(pattern);
        }
        Action::Play => effects.play = sheet.measure.steps.get(pane.step).copied(),
        Action::Stop => (effects.stop, effects.stop_listen) = (true, true),
        Action::Undo => effects.undo = true,
        Action::Cancel => effects.stop_listen = true,
        Action::Zoom(zoom) => pane.zoom = zoom.max(MIN_ZOOM),
    }
    Ok(effects)
}

fn toggle(
    pane: &Pane,
    sheet: &Sheet,
    clip: &[seq::Event],
    effects: &mut Effects,
) -> Result<(), String> {
    let pitch = pane.cursor();
    let (edit, toggled) =
        seq::toggle(clip, &sheet.measure, pitch, pane.step).map_err(|e| e.to_string())?;
    if toggled == seq::Toggled::Placed {
        effects.listen = Some(listen(clip, pitch));
    }
    effects.write = written(sheet, clip, edit);
    Ok(())
}

fn listen(events: &[seq::Event], pitch: u8) -> Listen {
    let (group, channel) = seq::notes(events)
        .into_iter()
        .min_by_key(|n| n.on)
        .map_or((0, 0), |n| (n.group, n.channel));
    Listen {
        pitch,
        group,
        channel,
    }
}

/// `edit` with a NOOP added at the pattern's end when the clip has none there; `None` for no
/// change.
fn written(sheet: &Sheet, clip: &[seq::Event], mut edit: seq::Edit) -> Option<seq::Edit> {
    if edit.is_empty() {
        return None;
    }
    let end = sheet.measure.end;
    if !(clip.iter()).any(|e| e.tick == end && e.words.first() == Some(&0)) {
        edit.add.push(seq::Event {
            tick: end,
            words: vec![0],
        });
    }
    Some(edit)
}
