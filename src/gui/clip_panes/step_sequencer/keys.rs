//! The step sequencer's keys of `keybinds.toml` and the action each one sends.
use crate::keybinds::{self, Command};
use eframe::egui;

/// Each command with the `repl.stepSequencer.do` action it sends and whether a held key
/// repeats it: the row, step and page moves do.
const KEYS: [(Command, &str, bool); 22] = [
    (Command::StepRowNext, "row-next", true),
    (Command::StepRowPrev, "row-prev", true),
    (Command::StepStepNext, "step-next", true),
    (Command::StepStepPrev, "step-prev", true),
    (Command::StepOctaveUp, "octave-up", false),
    (Command::StepOctaveDown, "octave-down", false),
    (Command::StepToggle, "toggle", false),
    (Command::StepExtend, "extend", false),
    (Command::StepShorten, "shorten", false),
    (Command::StepFilter, "filter", false),
    (Command::StepPageNext, "page-next", true),
    (Command::StepPagePrev, "page-prev", true),
    (Command::StepAPrev, "a-prev", false),
    (Command::StepANext, "a-next", false),
    (Command::StepBPrev, "b-prev", false),
    (Command::StepBNext, "b-next", false),
    (Command::StepLoop, "loop", false),
    (Command::StepSolo, "solo", false),
    (Command::StepPlay, "play", false),
    (Command::StepStop, "stop", false),
    (Command::StepCancel, "cancel", false),
    (Command::StepUndo, "undo", false),
];

pub const CANCEL: &str = "cancel";

/// Where the focus id of the step sequencer pane that last had focus is kept.
fn last_focused() -> egui::Id {
    egui::Id::unique("step-sequencer-last-focused")
}

/// Whether a step sequencer pane has focus.
pub(in crate::gui) fn focused(ctx: &egui::Context) -> bool {
    let id = ctx.data(|data| data.get_temp::<egui::Id>(last_focused()));
    id.is_some_and(|id| ctx.memory(|memory| memory.has_focus(id)))
}

/// Notes `focus` as the step sequencer pane that has focus.
pub fn note_focus(ctx: &egui::Context, focus: egui::Id) {
    ctx.data_mut(|data| data.insert_temp(last_focused(), focus));
}

/// Consumes this frame's presses of the step sequencer's keys; returns their actions in
/// command order, a key pressed twice giving its action twice.
pub fn take(input: &mut egui::InputState) -> Vec<&'static str> {
    debug_assert_eq!(KEYS.map(|(command, ..)| command), Command::STEP_SEQUENCER);
    let mut actions = Vec::new();
    for (command, action, repeat) in KEYS {
        let count = keybinds::presses(input, command, repeat);
        actions.extend(std::iter::repeat_n(action, count));
    }
    actions
}

/// The hover text of each toolbar control: the keys of its commands.
pub fn hints() -> [String; 7] {
    let pair = |a, b| format!("{} / {}", keybinds::text(a), keybinds::text(b));
    [
        keybinds::text(Command::StepPagePrev).into(),
        keybinds::text(Command::StepPageNext).into(),
        pair(Command::StepAPrev, Command::StepANext),
        pair(Command::StepBPrev, Command::StepBNext),
        keybinds::text(Command::StepLoop).into(),
        keybinds::text(Command::StepSolo).into(),
        keybinds::text(Command::StepFilter).into(),
    ]
}
