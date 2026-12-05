//! The rows the list shows: every event in Raw mode. In Notes mode, none of the note-offs
//! paired with a note-on nor of the NOOPs that keep a clip's length, one row for each run of other events between note-ons so that a
//! stream of controllers does not bury them, and a row for each beat up to the last event's
//! whose start has no row, one for a whole measure with none, as cat-smf-editor's note view.
use super::cells::note_on;
use super::cursor::Cursor;
use super::meter::Meter;
use repl_extension_api::clips::Event;
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// An event, by its index into the events.
    Event(usize),
    /// The start of a beat with no event there, or with `measure` of a whole measure.
    Beat { measure: bool },
}

pub struct Rows {
    pub shown: Vec<Shown>,
    /// The timeline tick of each shown row.
    pub at: Vec<i64>,
    /// Notes mode: the events of each run folded into its first's row, in order.
    folds: Vec<Vec<usize>>,
}

impl Rows {
    /// The rows of `events` at timeline ticks `at` in Raw (`raw`) or Notes mode.
    pub fn new(events: &[Event], at: &[i64], raw: bool, meter: &Meter) -> Self {
        let mut skipped = vec![false; events.len()];
        if !raw {
            for off in events.iter().filter_map(|event| event.off) {
                if let Some(skipped) = skipped.get_mut(off) {
                    *skipped = true;
                }
            }
            for (skipped, event) in skipped.iter_mut().zip(events) {
                *skipped |= noop(event);
            }
        }
        let folds = match raw {
            true => vec![],
            false => folds(events, &skipped),
        };
        let mut hidden = skipped;
        for fold in &folds {
            for &index in &fold[1..] {
                hidden[index] = true;
            }
        }
        let shown: Vec<usize> = (0..events.len()).filter(|&index| !hidden[index]).collect();
        let ticks: Vec<i64> = shown.iter().map(|&index| at[index]).collect();
        // A clip's closing NOOP sits on the tick after its last beat.
        let ends = (events.iter().zip(at)).map(|(event, &tick)| match noop(event) {
            true => (tick - 1).max(0),
            false => tick,
        });
        let beats = match (raw, ends.max()) {
            (false, Some(last)) => empty_beats(&ticks, last, meter),
            _ => vec![],
        };
        let mut rows = Self {
            shown: Vec::with_capacity(shown.len() + beats.len()),
            at: Vec::with_capacity(shown.len() + beats.len()),
            folds,
        };
        let mut beats = beats.into_iter().peekable();
        for (index, tick) in shown.into_iter().zip(ticks) {
            while let Some((beat, measure)) = beats.next_if(|(beat, _)| *beat < tick) {
                rows.push(Shown::Beat { measure }, beat);
            }
            rows.push(Shown::Event(index), tick);
        }
        for (beat, measure) in beats {
            rows.push(Shown::Beat { measure }, beat);
        }
        rows
    }

    /// The events folded into the row of event `head`, when it is a fold's.
    pub fn fold(&self, head: usize) -> Option<&[usize]> {
        let at = self.folds.binary_search_by_key(&head, |fold| fold[0]);
        at.ok().map(|at| self.folds[at].as_slice())
    }

    /// The events of the shown rows in `selection`, a folded row standing for every event
    /// folded into it; a hidden note-off goes with its note-on.
    pub fn chosen(&self, selection: RangeInclusive<usize>) -> Vec<usize> {
        let shown = self.shown.iter().filter_map(|shown| match shown {
            Shown::Event(index) if selection.contains(index) => Some(*index),
            _ => None,
        });
        shown
            .flat_map(|index| self.fold(index).map_or(vec![index], <[usize]>::to_vec))
            .collect()
    }

    fn push(&mut self, shown: Shown, tick: i64) {
        self.shown.push(shown);
        self.at.push(tick);
    }

    /// The shown row of event `index`; for a hidden one, the shown row before it, or the
    /// first with none before.
    fn place(&self, index: usize) -> Option<usize> {
        let before = (self.shown.iter().enumerate()).rfind(|(_, shown)| match shown {
            Shown::Event(shown) => *shown <= index,
            Shown::Beat { .. } => false,
        });
        match before {
            Some((row, _)) => Some(row),
            None => (!self.shown.is_empty()).then_some(0),
        }
    }

    /// `cursor` over events as a cursor over the shown rows.
    pub fn to_shown(&self, cursor: Cursor) -> Option<Cursor> {
        match cursor {
            Cursor::Row(index) => self.place(index).map(Cursor::Row),
            gap => Some(gap),
        }
    }

    /// `cursor` over the shown rows as a cursor over events; a row with no event is its tick.
    pub fn to_event(&self, cursor: Cursor) -> Cursor {
        match cursor {
            Cursor::Row(row) => match self.shown[row] {
                Shown::Event(index) => Cursor::Row(index),
                Shown::Beat { .. } => Cursor::Gap(self.at[row]),
            },
            gap => gap,
        }
    }

    /// `cursor` over events moved onto a shown row when it is on a hidden one.
    pub fn snap(&self, cursor: Cursor) -> Option<Cursor> {
        self.to_shown(cursor).map(|cursor| self.to_event(cursor))
    }

    /// The row the cursor is drawn on: an event's, or the row at a gap's tick.
    pub fn row_of(&self, cursor: Cursor) -> Option<usize> {
        match self.to_shown(cursor)? {
            Cursor::Row(row) => Some(row),
            Cursor::Gap(tick) => self.at.binary_search(&tick).ok(),
        }
    }
}

/// Whether `event` is a NOOP, which a clip may end with to keep its length.
fn noop(event: &Event) -> bool {
    event.words.first() == Some(&0)
}

/// The runs of two or more events between note-ons that are not `skipped`: a skipped event
/// has no row, so it does not split a run.
fn folds(events: &[Event], skipped: &[bool]) -> Vec<Vec<usize>> {
    let mut found = vec![];
    let mut run = vec![];
    for (index, event) in events.iter().enumerate() {
        if skipped[index] {
            continue;
        }
        if note_on(&event.words).is_some() {
            found.push(std::mem::take(&mut run));
        } else {
            run.push(index);
        }
    }
    found.push(run);
    found.retain(|run| run.len() > 1);
    found
}

/// The starts of the beats to the beat of `last` with no row at `ticks` (ascending), each
/// with whether it stands for a whole measure with no row.
fn empty_beats(ticks: &[i64], last: i64, meter: &Meter) -> Vec<(i64, bool)> {
    let end = meter.beat_start(last);
    let has = |tick: i64| ticks.binary_search(&tick).is_ok();
    let mut found = vec![];
    let mut beat = 0;
    while beat <= end {
        let position = meter.position(beat);
        if position.beat == 0 && position.tick == 0 {
            let next = meter.measure_start(position.measure + 1);
            let first = ticks.partition_point(|&tick| tick < beat);
            if ticks.get(first).is_none_or(|&tick| tick >= next) {
                found.push((beat, true));
                beat = next;
                continue;
            }
        }
        if !has(beat) {
            found.push((beat, false));
        }
        beat = meter.next_beat(beat);
    }
    found
}
