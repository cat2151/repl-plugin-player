//! The Song and Pattern list panes' keys of `keybinds.toml` and the action each one sends to
//! its pane.
use crate::{
    extension::{PATTERN_LIST, SONG},
    keybinds::{self, Command},
};
use eframe::egui;

/// Each command of the Song with the action name the pane knows it by.
const SONG_KEYS: [(Command, &str); 13] = [
    (Command::SongMeasureNext, "measure-next"),
    (Command::SongMeasurePrev, "measure-prev"),
    (Command::SongLaneNext, "lane-next"),
    (Command::SongLanePrev, "lane-prev"),
    (Command::SongPlace, "place"),
    (Command::SongMoveRight, "move-right"),
    (Command::SongMoveLeft, "move-left"),
    (Command::SongMoveDown, "move-down"),
    (Command::SongMoveUp, "move-up"),
    (Command::SongRemove, "remove"),
    (Command::SongComment, "comment"),
    (Command::SongEdit, "edit"),
    (Command::SongCandidates, "candidates"),
];

/// Each command of the Pattern list with the action name the pane knows it by.
const PATTERN_LIST_KEYS: [(Command, &str); 3] = [
    (Command::PatternListNext, "next"),
    (Command::PatternListPrev, "prev"),
    (Command::PatternListToSong, "song"),
];

/// The id the focus of the pane `(name, id)` is on.
pub(in crate::gui) fn focus_id(name: &str, id: Option<&str>) -> egui::Id {
    egui::Id::unique(("pattern-song-focus", name, id))
}

/// Consumes this frame's presses of the keys of the pane `name` while `focus` has focus;
/// returns their actions in the order pressed.
pub(super) fn take(ui: &egui::Ui, name: &str, focus: egui::Id) -> Vec<&'static str> {
    let keys: &[(Command, &'static str)] = match name {
        SONG => &SONG_KEYS,
        PATTERN_LIST => &PATTERN_LIST_KEYS,
        _ => return Vec::new(),
    };
    if !ui.memory(|memory| memory.has_focus(focus)) {
        return Vec::new();
    }
    let commands: Vec<_> = keys.iter().map(|(command, _)| *command).collect();
    let pressed = ui.input_mut(|input| keybinds::presses_in_order(input, &commands));
    let name = |command| {
        keys.iter()
            .find(|(bound, _)| *bound == command)
            .map(|k| k.1)
    };
    pressed.into_iter().filter_map(name).collect()
}
