//! The event list's keys of `keybinds.toml` and the action each one sends to its pane.
use crate::keybinds::{self, Command};
use eframe::egui;

/// Each command with the action name the pane knows it by.
const KEYS: [(Command, &str); 32] = [
    (Command::EventRowNext, "row-next"),
    (Command::EventRowPrev, "row-prev"),
    (Command::EventPageNext, "page-next"),
    (Command::EventPagePrev, "page-prev"),
    (Command::EventFirst, "first"),
    (Command::EventLast, "last"),
    (Command::EventMeasureNext, "measure-next"),
    (Command::EventMeasurePrev, "measure-prev"),
    (Command::EventBeatNext, "beat-next"),
    (Command::EventBeatPrev, "beat-prev"),
    (Command::EventTrackNext, "track-next"),
    (Command::EventTrackPrev, "track-prev"),
    (Command::EventPlay, "play"),
    (Command::EventStop, "stop"),
    (Command::EventSelect, "select"),
    (Command::EventClearSelection, "clear-selection"),
    (Command::EventRepeat, "repeat"),
    (Command::EventClearRepeat, "clear-repeat"),
    (Command::EventDelete, "delete"),
    (Command::EventCrop, "crop"),
    (Command::EventQuantize, "quantize"),
    (Command::EventDuplicate, "duplicate"),
    (Command::EventInsertBefore, "insert-before"),
    (Command::EventMode, "mode"),
    (Command::EventPitch, "pitch"),
    (Command::EventVelocity, "velocity"),
    (Command::EventDuration, "duration"),
    (Command::EventMbt, "mbt"),
    (Command::EventRaw, "raw"),
    (Command::EventDelta, "delta"),
    (Command::EventAgain, "again"),
    (Command::EventUndo, "undo"),
];

/// The id the focus of the pane `(name, id)` is on.
pub(in crate::gui) fn focus_id(name: &str, id: Option<&str>) -> egui::Id {
    egui::Id::unique(("event-list-focus", name, id))
}

/// Where the focus id of the event list pane that last had focus is kept.
fn last_focused() -> egui::Id {
    egui::Id::unique("event-list-last-focused")
}

/// Whether an event list pane has focus.
pub(in crate::gui) fn focused(ctx: &egui::Context) -> bool {
    let id = ctx.data(|data| data.get_temp::<egui::Id>(last_focused()));
    id.is_some_and(|id| ctx.memory(|memory| memory.has_focus(id)))
}

/// Consumes this frame's presses of the event list's keys while `focus` has focus; returns
/// their actions in the order pressed.
pub(crate) fn take(ui: &egui::Ui, focus: egui::Id) -> Vec<&'static str> {
    if !ui.memory(|memory| memory.has_focus(focus)) {
        return Vec::new();
    }
    ui.data_mut(|data| data.insert_temp(last_focused(), focus));
    let commands = KEYS.map(|(command, _)| command);
    let pressed = ui.input_mut(|input| keybinds::presses_in_order(input, &commands));
    let name = |command| {
        KEYS.iter()
            .find(|(bound, _)| *bound == command)
            .map(|k| k.1)
    };
    pressed.into_iter().filter_map(name).collect()
}
