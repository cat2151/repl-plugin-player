//! The actions the app sends for the pane's keys of `keybinds.toml`, by name.
use super::cell_edit::Column;
use super::cursor::Move;
use super::edits::Edit;
use eframe::egui;

#[derive(Clone, Copy)]
pub enum Action {
    Cursor(Move),
    /// Switch between Notes and Raw mode.
    Mode,
    /// Show the next (`true`) or previous track.
    Track(bool),
    /// Play from the cursor's position, again from there while playing.
    Play,
    /// Stop playing and drop the repeat.
    Stop,
    /// Anchor the selection on the cursor's row, or drop the selection.
    Anchor,
    ClearSelection,
    /// Repeat the measures of the selection, or of the cursor.
    Repeat,
    ClearRepeat,
    Edit(Edit),
    /// Type a value into the column of the cursor's row.
    Cell(Column),
    /// Make the last typed value again on the cursor's row.
    Again,
    Undo,
}

/// The rows a page moves.
const PAGE: isize = 10;

const ACTIONS: [(&str, Action); 32] = [
    ("row-next", Action::Cursor(Move::Rows(1))),
    ("row-prev", Action::Cursor(Move::Rows(-1))),
    ("page-next", Action::Cursor(Move::Rows(PAGE))),
    ("page-prev", Action::Cursor(Move::Rows(-PAGE))),
    ("first", Action::Cursor(Move::First)),
    ("last", Action::Cursor(Move::Last)),
    ("measure-next", Action::Cursor(Move::Measure(true))),
    ("measure-prev", Action::Cursor(Move::Measure(false))),
    ("beat-next", Action::Cursor(Move::Beat(true))),
    ("beat-prev", Action::Cursor(Move::Beat(false))),
    ("track-next", Action::Track(true)),
    ("track-prev", Action::Track(false)),
    ("play", Action::Play),
    ("stop", Action::Stop),
    ("select", Action::Anchor),
    ("clear-selection", Action::ClearSelection),
    ("repeat", Action::Repeat),
    ("clear-repeat", Action::ClearRepeat),
    ("delete", Action::Edit(Edit::Delete)),
    ("crop", Action::Edit(Edit::Crop)),
    ("quantize", Action::Edit(Edit::Quantize)),
    ("duplicate", Action::Edit(Edit::Duplicate)),
    ("insert-before", Action::Edit(Edit::InsertBefore)),
    ("mode", Action::Mode),
    ("pitch", Action::Cell(Column::Pitch)),
    ("velocity", Action::Cell(Column::Velocity)),
    ("duration", Action::Cell(Column::Duration)),
    ("mbt", Action::Cell(Column::Mbt)),
    ("raw", Action::Cell(Column::Raw)),
    ("delta", Action::Cell(Column::Delta)),
    ("again", Action::Again),
    ("undo", Action::Undo),
];

/// The actions of `keys`, the names the app sent this frame; an unknown name is left out.
/// While the pane has focus, arrow keys and `Escape` stay with it instead of moving or
/// dropping focus.
pub fn actions(ui: &egui::Ui, focus: egui::Id, keys: &[&str]) -> Vec<Action> {
    if ui.memory(|memory| memory.has_focus(focus)) {
        let filter = egui::EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
            ..Default::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(focus, filter));
    }
    let action = |name: &&str| ACTIONS.iter().find(|(known, _)| known == name);
    keys.iter()
        .filter_map(action)
        .map(|(_, action)| *action)
        .collect()
}
