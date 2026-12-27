//! What the Pattern Sequencer pane draws of the shown pattern: every measure as one grid,
//! with a drag in progress applied and the playhead's step.
use super::{events, Pane};
use crate::Pattern;
use repl_extension_api::step_sequencer as api;
use step_sequencer as seq;

pub struct View {
    pub grid: api::Grid,
    /// The first step of each measure.
    pub bars: Vec<usize>,
    pub rows: api::RowSet,
}

/// The pane's grid of `pattern`; `playing` is the pattern's tick the playhead is at.
pub fn view(
    pane: &mut Pane,
    pattern: &Pattern,
    gesture: Option<&api::Gesture>,
    playing: Option<u64>,
) -> View {
    let shown = pane.shown(pattern);
    let sheet = &shown.sheet;
    let measure = &sheet.measure;
    let layout = &shown.layout;
    let before = events(&pattern.events);
    let edit = gesture.and_then(|gesture| match gesture {
        api::Gesture::Draw(points) => {
            seq::draw(&sheet.grid, &before, measure, &layout.rows, points).ok()
        }
        api::Gesture::Resize { pitch, step, to } => {
            seq::resize_to(&sheet.grid, &before, measure, *pitch, *step, *to).ok()
        }
    });
    let notes = edit.map_or_else(
        || shown.notes.clone(),
        |edit| seq::notes(&edit.apply(&before)),
    );
    let rows = (layout.rows.iter())
        .map(|&pitch| {
            let cells = seq::cells(&sheet.grid, &notes, measure, pitch);
            let outside = (cells.iter().enumerate())
                .map(|(step, &cell)| layout.outside(pitch, step, cell))
                .collect();
            let ends = (0..measure.len())
                .map(|step| {
                    let (start, end) = measure.bounds(step);
                    let mut same = notes.iter().filter(|n| n.pitch == pitch);
                    same.any(|n| n.end > start && n.end <= end)
                })
                .collect();
            api::Row {
                pitch,
                label: seq::name(pitch),
                black: seq::black(pitch),
                cells: cells.into_iter().map(cell).collect(),
                outside,
                ends,
            }
        })
        .collect();
    let spread = (shown.notes.iter())
        .filter_map(|n| layout.rows.iter().position(|&p| p == n.pitch))
        .fold(None, |span: Option<(usize, usize)>, row| {
            Some(span.map_or((row, row), |(top, bottom)| (top.min(row), bottom.max(row))))
        });
    let cursor = gesture.map_or((pane.cursor(), pane.step), |gesture| match gesture {
        api::Gesture::Draw(points) => *points.last().unwrap_or(&(pane.cursor(), pane.step)),
        api::Gesture::Resize { pitch, to, .. } => (*pitch, *to),
    });
    let playing = playing
        .filter(|&tick| tick < measure.end)
        .and_then(|tick| measure.steps.partition_point(|&s| s <= tick).checked_sub(1));
    View {
        grid: api::Grid {
            rows,
            steps: measure.len(),
            tonic: layout.tonic,
            cursor,
            playing,
            spread,
        },
        bars: sheet.bars.clone(),
        rows: row_set(pane.set),
    }
}

/// The pane's row set as the step sequencer's core names it.
pub fn set(rows: api::RowSet) -> seq::Set {
    match rows {
        api::RowSet::Chromatic => seq::Set::Chromatic,
        api::RowSet::Scale => seq::Set::Scale,
        api::RowSet::Penta => seq::Set::Penta,
        api::RowSet::Chord => seq::Set::Chord,
    }
}

fn row_set(set: seq::Set) -> api::RowSet {
    match set {
        seq::Set::Chromatic => api::RowSet::Chromatic,
        seq::Set::Scale => api::RowSet::Scale,
        seq::Set::Penta => api::RowSet::Penta,
        seq::Set::Chord => api::RowSet::Chord,
    }
}

fn cell(cell: seq::Cell) -> api::Cell {
    match cell {
        seq::Cell::Empty => api::Cell::Empty,
        seq::Cell::Head { aligned } => api::Cell::Head { aligned },
        seq::Cell::Continuation { aligned } => api::Cell::Continuation { aligned },
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
