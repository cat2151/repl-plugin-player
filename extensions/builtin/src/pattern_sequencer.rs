//! The Pattern Sequencer: every measure of one pattern side by side as a grid of pitches by
//! 16th-note steps. The app holds the pattern and the pane's state; this draws the names, the
//! row sets, the zoom bar and the grid, and turns the mouse into actions. Cells, notes and the
//! cursor look as in the step sequencer.
use eframe::egui;
use repl_extension_api::{
    pattern_sequencer::{Action, PatternSequencerPane},
    step_sequencer::RowSet,
    Frame,
};

mod gesture;
mod grid;

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let pane = frame.pattern_sequencer.as_ref();
    let Some((pane, grid)) = pane.and_then(|pane| Some((pane, pane.grid?))) else {
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);
        return;
    };
    // The whole pane takes the focus, so the app's keys reach it.
    let area = ui.max_rect();
    let background = ui.interact(area, pane.focus, egui::Sense::click());
    let focused = background.has_focus();
    if focused {
        let filter = egui::EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
            ..Default::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(pane.focus, filter));
    }
    toolbar(ui, pane);
    let size = ui.available_size();
    ui.allocate_ui(size, |ui| grid::show(ui, pane, grid, focused));
    // egui drops the focus when a click lands on a widget above the pane's own, so the
    // release in the pane takes it again (`press_origin` is gone by then).
    let pressed = ui.input(|input| {
        let pointer = &input.pointer;
        let inside = pointer.interact_pos().is_some_and(|at| area.contains(at));
        (pointer.any_pressed() || pointer.any_released()) && inside
    });
    if pressed {
        ui.memory_mut(|memory| memory.request_focus(pane.focus));
    }
}

/// The track's and the pattern's names, and the row sets.
fn toolbar(ui: &mut egui::Ui, pane: &PatternSequencerPane) {
    ui.horizontal_wrapped(|ui| {
        ui.strong(pane.track);
        ui.label(pane.pattern);
        for set in RowSet::ALL {
            if ui.selectable_label(set == pane.rows, set.label()).clicked() {
                push(pane, Action::Rows(set));
            }
        }
    });
}

fn push(pane: &PatternSequencerPane, action: Action) {
    let mut actions = pane.actions.take();
    actions.push(action);
    pane.actions.set(actions);
}
