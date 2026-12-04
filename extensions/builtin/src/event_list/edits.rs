//! The changes the pane's edit keys ask for, over the chosen rows. A note-on and its
//! note-off go together.
use super::{
    cells,
    meter::{beats, ticks, Meter},
};
use repl_extension_api::clips::{Change, Event, Request};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Remove the chosen rows.
    Delete,
    /// Remove every row outside the selection.
    Crop,
    /// Move the chosen note-ons to the nearest sixteenth.
    Quantize,
    /// Copy the rows of the cursor's measure to the start of the next measure.
    Duplicate,
    /// Add a copy of the cursor's row before it.
    InsertBefore,
}

/// Sixteenths in a beat (a quarter note).
const GRID: f64 = 4.0;

/// The request for `edit` over the events of the `selection`, or without one the cursor's `row`; none
/// when it would change nothing. Cropping needs a selection; duplicating takes the measure
/// of the cursor's timeline `tick`.
pub fn request(
    edit: Edit,
    selection: Option<Vec<usize>>,
    row: Option<usize>,
    tick: Option<i64>,
    events: &[Event],
    meter: &Meter,
) -> Option<Request> {
    let chosen = || selection.clone().or(row.map(|row| vec![row]));
    let changes = match edit {
        Edit::Delete => {
            let chosen = chosen()?;
            removals(events, |row| chosen.contains(&row), true)
        }
        Edit::Crop => {
            let selection = selection.clone()?;
            removals(events, |row| selection.contains(&row), false)
        }
        Edit::Quantize => quantized(events, &chosen()?),
        Edit::Duplicate => duplicated(events, tick?, meter),
        Edit::InsertBefore => {
            let row = row?;
            let event = events.get(row)?;
            vec![Change::Insert {
                row,
                beat: event.beat,
                words: event.words.clone(),
            }]
        }
    };
    (!changes.is_empty()).then_some(Request::Edit(changes))
}

/// Removes the rows `chosen` names, or with `inside` false every other row. A note-on and its
/// note-off count as chosen when either of them is.
fn removals(events: &[Event], chosen: impl Fn(usize) -> bool, inside: bool) -> Vec<Change> {
    let mut partner = vec![None; events.len()];
    for (row, event) in events.iter().enumerate() {
        if let Some(off) = event.off.filter(|&off| off < events.len()) {
            partner[row] = Some(off);
            partner[off] = Some(row);
        }
    }
    (0..events.len())
        .filter(|&row| (chosen(row) || partner[row].is_some_and(&chosen)) == inside)
        .map(Change::Remove)
        .collect()
}

/// Moves each note-on of `rows` to the nearest sixteenth, and its note-off as far.
fn quantized(events: &[Event], rows: &[usize]) -> Vec<Change> {
    let mut changes = vec![];
    for &row in rows {
        let Some(event) = events.get(row) else {
            break;
        };
        if cells::note_on(&event.words).is_none() {
            continue;
        }
        let beat = (event.beat * GRID).round() / GRID;
        if ticks(beat) == ticks(event.beat) {
            continue;
        }
        let moved = beat - event.beat;
        let set = |row: usize, event: &Event| Change::Set {
            row,
            beat: event.beat + moved,
            words: event.words.clone(),
        };
        changes.push(set(row, event));
        if let Some(off) = event.off.and_then(|off| Some((off, events.get(off)?))) {
            changes.push(set(off.0, off.1));
        }
    }
    changes
}

/// Copies of the rows in the measure of `tick`, a measure later. A note-on in the measure
/// brings its note-off; a note-off whose note-on is outside stays behind.
fn duplicated(events: &[Event], tick: i64, meter: &Meter) -> Vec<Change> {
    let start = meter.measure_of(tick);
    let next = meter.measure_start(meter.position(tick).measure + 1);
    let inside = |event: &Event| (start..next).contains(&ticks(event.beat));
    let mut chosen = vec![false; events.len()];
    let mut partnered = vec![false; events.len()];
    for (row, event) in events.iter().enumerate() {
        if let Some(off) = event.off.filter(|&off| off < events.len()) {
            partnered[off] = true;
            if inside(event) {
                chosen[row] = true;
                chosen[off] = true;
            }
        }
    }
    for (row, event) in events.iter().enumerate() {
        if inside(event) && !partnered[row] {
            chosen[row] = true;
        }
    }
    let moved = beats(next - start);
    (events.iter().enumerate())
        .filter(|(row, _)| chosen[*row])
        .map(|(row, event)| Change::Insert {
            row,
            beat: event.beat + moved,
            words: event.words.clone(),
        })
        .collect()
}
