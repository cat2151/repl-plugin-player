//! The step sequencer: one measure of a track's MIDI clip as a grid of pitches by 16th-note
//! steps. The app holds the state and makes the edits; this draws the toolbar, the zoom bar
//! and the grid, and turns the mouse into actions. The look follows cat-smf-editor's melody
//! grid.
use eframe::egui::{self, Color32};
use repl_extension_api::{
    step_sequencer::{Action, StepSequencerPane},
    Frame,
};

mod gesture;
pub(crate) mod grid;
mod toolbar;
pub(crate) mod zoom;

/// The cursor and the playing line.
pub(crate) const ORANGE: Color32 = Color32::from_rgb(0xfd, 0x97, 0x1f);

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let Some(pane) = &frame.step_sequencer else {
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
    toolbar::show(ui, pane, frame.language);
    let error_height = if pane.error.is_some() {
        ui.spacing().interact_size.y + ui.spacing().item_spacing.y
    } else {
        0.0
    };
    if let Some(grid) = pane.grid {
        let height = (ui.available_height() - error_height).max(0.0);
        ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
            grid::show(ui, pane, grid, focused);
        });
    }
    if let Some(error) = pane.error {
        ui.colored_label(Color32::LIGHT_RED, error);
    }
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

fn push(pane: &StepSequencerPane, action: Action) {
    let mut actions = pane.actions.take();
    actions.push(action);
    pane.actions.set(actions);
}
