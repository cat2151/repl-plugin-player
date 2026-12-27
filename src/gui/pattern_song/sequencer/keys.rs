//! The Pattern Sequencer's keys: the step sequencer's keys of `keybinds.toml`, taken while a
//! Pattern Sequencer pane has focus.
use crate::gui::clip_panes::step_sequencer::keys as step_keys;
use eframe::egui;

pub(super) use step_keys::CANCEL;

/// Where the focus id of the Pattern Sequencer pane that last had focus is kept.
fn last_focused() -> egui::Id {
    egui::Id::unique("pattern-sequencer-last-focused")
}

/// Whether a Pattern Sequencer pane has focus.
pub(in crate::gui) fn focused(ctx: &egui::Context) -> bool {
    let id = ctx.data(|data| data.get_temp::<egui::Id>(last_focused()));
    id.is_some_and(|id| ctx.memory(|memory| memory.has_focus(id)))
}

/// This frame's presses of the step sequencer's keys while the pane of `focus` has focus,
/// as the step sequencer names their actions.
pub(super) fn take(ui: &egui::Ui, focus: egui::Id) -> Vec<&'static str> {
    if !ui.memory(|memory| memory.has_focus(focus)) {
        return Vec::new();
    }
    ui.data_mut(|data| data.insert_temp(last_focused(), focus));
    ui.input_mut(step_keys::take)
}
