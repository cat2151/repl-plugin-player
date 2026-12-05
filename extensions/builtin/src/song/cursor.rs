//! The Song's cursor: one cell, moved by the keys the app sends while the pane has focus and
//! by a click on a cell. The other keys act on the placement over the cursor's cell.
use eframe::egui;
use repl_extension_api::pattern_song::{Action, PatternSongPane, PlacementEntry};

/// A lane by its index from the top, and a one-based measure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub lane: usize,
    pub measure: u32,
}

/// The cursor's cell, held between frames.
#[derive(Clone, Copy)]
struct Held {
    cell: Cell,
    /// A move sent for the placement over the cell: the cursor goes to its new start once the
    /// placement is seen there, and stays when the move was refused.
    follow: Option<(u64, Cell)>,
}

/// The cursor as this frame's keys left it.
pub struct Cursor {
    pub cell: Cell,
    /// Whether the pane has focus; the cursor is drawn only then.
    pub focused: bool,
    /// Whether a key moved it this frame, so its cell is scrolled into view.
    pub moved: bool,
}

fn id(pane: &PatternSongPane) -> egui::Id {
    pane.focus.with("song-cursor")
}

/// Keeps the pane's focus alive over `rect`, takes this frame's keys and returns the cursor
/// with the actions the keys ask for. While the pane has focus, arrow keys and `Escape` stay
/// with it instead of moving or dropping focus.
pub fn keys(ui: &mut egui::Ui, pane: &PatternSongPane, rect: egui::Rect) -> (Cursor, Vec<Action>) {
    ui.interact(rect, pane.focus, egui::Sense::FOCUSABLE);
    let focused = ui.memory(|memory| memory.has_focus(pane.focus));
    if focused {
        let filter = egui::EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
            ..Default::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(pane.focus, filter));
    }
    let held = ui.data(|data| data.get_temp::<Held>(id(pane)));
    let mut cell = held.map(|h| h.cell).unwrap_or(Cell {
        lane: 0,
        measure: 1,
    });
    if let Some((placement, to)) = held.and_then(|h| h.follow) {
        let lane = pane.lanes.get(to.lane).map(|l| l.id);
        let arrived = (pane.placements.iter())
            .any(|p| p.id == placement && Some(p.lane) == lane && p.measure == to.measure);
        if arrived {
            cell = to;
        }
    }
    let mut follow = None;
    let mut actions = Vec::new();
    let before = cell;
    for key in pane.keys {
        let last = pane.lanes.len().saturating_sub(1);
        match *key {
            "measure-next" => cell.measure += 1,
            "measure-prev" => cell.measure = (cell.measure - 1).max(1),
            "lane-next" => cell.lane = (cell.lane + 1).min(last),
            "lane-prev" => cell.lane = cell.lane.saturating_sub(1),
            _ => {
                let action = act(pane, cell, key);
                if let Some(Action::Move {
                    placement,
                    lane,
                    measure,
                }) = &action
                {
                    let lane = pane.lanes.iter().position(|l| l.id == *lane);
                    follow = lane.map(|lane| {
                        (
                            *placement,
                            Cell {
                                lane,
                                measure: *measure,
                            },
                        )
                    });
                }
                actions.extend(action);
            }
        }
    }
    cell.lane = cell.lane.min(pane.lanes.len().saturating_sub(1));
    ui.data_mut(|data| data.insert_temp(id(pane), Held { cell, follow }));
    let cursor = Cursor {
        cell,
        focused,
        moved: cell != before,
    };
    (cursor, actions)
}

/// Moves the cursor to `cell` and gives the pane focus, as a click on the cell does.
pub fn click(ui: &egui::Ui, pane: &PatternSongPane, cell: Cell) {
    ui.data_mut(|data| data.insert_temp(id(pane), Held { cell, follow: None }));
    ui.memory_mut(|memory| memory.request_focus(pane.focus));
}

/// The placement over the lane `lane` at `measure`.
pub fn covering<'a>(
    pane: &'a PatternSongPane,
    lane: u64,
    measure: u32,
) -> Option<&'a PlacementEntry> {
    (pane.placements.iter())
        .find(|p| p.lane == lane && (p.measure..p.measure + p.measures).contains(&measure))
}

/// The action of `key` on the cell: nothing on an empty cell, or for `place` while no pattern
/// loops. `candidates` leaves the cell for the Pattern list.
fn act(pane: &PatternSongPane, cell: Cell, key: &str) -> Option<Action> {
    if key == "candidates" {
        return Some(Action::FocusPatternList);
    }
    let lane = pane.lanes.get(cell.lane)?.id;
    if key == "place" {
        return Some(Action::Place {
            pattern: pane.auditioning?,
            lane,
            measure: cell.measure,
        });
    }
    let placement = covering(pane, lane, cell.measure)?;
    let to = |lane: Option<usize>, measure: u32| {
        Some(Action::Move {
            placement: placement.id,
            lane: pane.lanes.get(lane?)?.id,
            measure,
        })
    };
    let (at, start) = (Some(cell.lane), placement.measure);
    match key {
        "move-right" => to(at, start + 1),
        "move-left" => to(at, start.checked_sub(1).filter(|&m| m >= 1)?),
        "move-down" => to(cell.lane.checked_add(1), start),
        "move-up" => to(cell.lane.checked_sub(1), start),
        "remove" => Some(Action::Remove(placement.id)),
        "comment" => Some(Action::ToggleComment(placement.id)),
        "edit" => Some(Action::Audition(placement.pattern)),
        _ => None,
    }
}
