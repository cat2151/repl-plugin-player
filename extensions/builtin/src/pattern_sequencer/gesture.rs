//! Drags on the grid, as in the step sequencer: from an empty cell a drag draws notes through
//! the cells it passes, across measures; from the last 7 px of a note's last cell it moves
//! the note's end. The app shows the drag as it goes and makes it one edit on release.
use super::grid::Geometry;
use super::push;
use crate::step_sequencer::grid::{CELL, HEADER};
use eframe::egui::{self, Pos2};
use repl_extension_api::{
    pattern_sequencer::{Action, PatternSequencerPane},
    step_sequencer::{Cell, Gesture, Grid},
};

/// How close to a note's right end a drag moves the end.
const END: f32 = 7.0;
/// egui's farthest move that is still a click.
const CLICK: f32 = 6.0;

/// The row and step of the cell at `pos`; none under the row names.
fn at(geometry: &Geometry, grid: &Grid, pos: Pos2) -> Option<(usize, usize)> {
    let rect = geometry.rect;
    let inside = geometry.clip.contains(pos) && pos.x > geometry.names_right();
    if !inside || pos.y < rect.top() + HEADER {
        return None;
    }
    let row = ((pos.y - rect.top() - HEADER) / geometry.row_h).floor() as usize;
    let step = (0..grid.steps).find(|&step| {
        let left = geometry.left(step);
        (left..left + CELL.x).contains(&pos.x)
    })?;
    (row < grid.rows.len()).then_some((row, step))
}

/// Whether `pos` is on the right end of a note ending in the cell.
fn on_end(geometry: &Geometry, grid: &Grid, (row, step): (usize, usize), pos: Pos2) -> bool {
    let lane = &grid.rows[row];
    lane.cells[step] != Cell::Empty
        && lane.ends[step]
        && pos.x >= geometry.left(step) + CELL.x - END
}

/// A drag pressed and released on the grid between two frames, as fast input can deliver:
/// egui then reports no drag, and the button is already up.
fn completed(ui: &egui::Ui, geometry: &Geometry) -> Option<(Pos2, Pos2)> {
    let (from, to) = ui.input(|input| {
        let (mut presses, mut start, mut pair) = (0, None, None);
        for event in &input.events {
            if let egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                ..
            } = *event
            {
                if pressed {
                    presses += 1;
                    start = Some(pos);
                } else if let Some(start) = start.take() {
                    pair = Some((start, pos));
                }
            }
        }
        let down = input.pointer.button_down(egui::PointerButton::Primary);
        pair.filter(|_| presses == 1 && !down)
    })?;
    (from.distance(to) > CLICK && geometry.clip.contains(from)).then_some((from, to))
}

pub fn interact(
    ui: &egui::Ui,
    response: &egui::Response,
    pane: &PatternSequencerPane,
    grid: &Grid,
    geometry: &Geometry,
) {
    if let Some(pos) = response.hover_pos() {
        if at(geometry, grid, pos).is_some_and(|cell| on_end(geometry, grid, cell, pos)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
    }
    let mut gesture = pane.gesture.take();
    let completed = completed(ui, geometry);
    let origin = completed.map(|(from, _)| from).or_else(|| {
        response
            .drag_started_by(egui::PointerButton::Primary)
            .then(|| ui.input(|input| input.pointer.press_origin()))
            .flatten()
    });
    if let Some(origin) = origin {
        gesture = at(geometry, grid, origin).and_then(|(row, step)| {
            let pitch = grid.rows[row].pitch;
            if on_end(geometry, grid, (row, step), origin) {
                Some(Gesture::Resize {
                    pitch,
                    step,
                    to: step,
                })
            } else if grid.rows[row].cells[step] == Cell::Empty {
                Some(Gesture::Draw(vec![(pitch, step)]))
            } else {
                // The middle of a note does nothing.
                None
            }
        });
    }
    let pointer = (completed.map(|(_, to)| to)).or_else(|| ui.input(|i| i.pointer.interact_pos()));
    if let (Some(gesture), Some(pos)) = (gesture.as_mut(), pointer) {
        if let Some((row, step)) = at(geometry, grid, pos) {
            match gesture {
                Gesture::Resize { to, .. } => *to = step,
                Gesture::Draw(points) => {
                    let cell = (grid.rows[row].pitch, step);
                    if points.last() != Some(&cell) {
                        points.push(cell);
                    }
                }
            }
            ui.ctx().request_repaint();
        }
    }
    if ui.input(|input| input.pointer.primary_released()) {
        if let Some(gesture) = gesture.take() {
            push(pane, Action::Gesture(gesture));
        }
    }
    if !ui.input(|input| input.pointer.primary_down()) {
        gesture = None;
    }
    pane.gesture.set(gesture);
}
