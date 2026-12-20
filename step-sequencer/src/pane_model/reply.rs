//! A pane's state as `repl.stepSequencer.state` returns it.
use super::{context::Context, pane};
use crate as seq;
use serde_json::{json, Value};

/// Rows run highest first; `cells` and `outside` are `[row][step]`. Without a clip holding
/// the measure there is no grid, and `error` says why.
pub fn state(pane: &mut pane::Pane, context: &Context) -> Value {
    let mut state = json!({"trackId":context.track_id, "measure":pane.measure, "a":pane.a,
        "b":pane.b, "loop":pane.looping, "solo":pane.solo, "zoom":pane.zoom,
        "rowSet":pane::set_name(pane.set), "clipId":null, "steps":0, "rows":[], "labels":[], "cells":[],
        "outside":[], "cursor":null, "playing":null, "tonic":null, "error":pane.error});
    let shown = match pane.shown(context) {
        Ok(shown) => shown,
        Err(error) => {
            state["error"] = json!(pane.error.clone().unwrap_or(error));
            return state;
        }
    };
    let grid = &shown.clip.grid;
    let rows = &shown.layout.rows;
    let cells: Vec<Vec<seq::Cell>> = rows
        .iter()
        .map(|&pitch| seq::cells(grid, &shown.notes, &shown.measure, pitch))
        .collect();
    let outside: Vec<Vec<bool>> = rows
        .iter()
        .zip(&cells)
        .map(|(&pitch, row)| {
            row.iter()
                .enumerate()
                .map(|(step, &cell)| shown.layout.outside(pitch, step, cell))
                .collect()
        })
        .collect();
    let cells: Vec<Vec<Value>> = cells
        .iter()
        .map(|row| row.iter().map(|&c| cell(c)).collect())
        .collect();
    let playing = context
        .view
        .playing
        .then(|| shown.measure.step_at(context.view.playhead))
        .flatten();
    state["clipId"] = json!(shown.clip.id);
    state["steps"] = json!(shown.measure.len());
    state["rows"] = json!(rows);
    state["labels"] = rows.iter().map(|&pitch| shown.label(pitch)).collect();
    state["cells"] = json!(cells);
    state["outside"] = json!(outside);
    state["cursor"] = json!({"pitch":pane.cursor(), "step":pane.step});
    state["playing"] = json!(playing);
    state["tonic"] = json!(shown.layout.tonic);
    state
}

fn cell(cell: seq::Cell) -> Value {
    match cell {
        seq::Cell::Empty => json!({"kind":"empty", "aligned":true}),
        seq::Cell::Head { aligned } => json!({"kind":"head", "aligned":aligned}),
        seq::Cell::Continuation { aligned } => json!({"kind":"continuation", "aligned":aligned}),
    }
}
