//! `next_tab` and `previous_tab`: the tabs of the focused group. egui_tiles' own cycling
//! stays off, because it picks the group under the pointer and runs after the editor has
//! typed the Tab.
use super::{Pane, Panes, geometry};
use crate::keybinds::{Command, presses_in_order};
use eframe::egui;
use egui_tiles::{Container, Tile, TileId, Tiles, Tree};

impl Panes<'_> {
    /// Runs before the tree is drawn, so no widget sees the keys, not even where there is
    /// no other tab to show.
    pub(super) fn tab_shortcuts(
        &mut self,
        ui: &egui::Ui,
        tree: &mut Tree<Pane>,
        focus: &mut Option<TileId>,
    ) {
        let pressed = ui
            .input_mut(|input| presses_in_order(input, &[Command::NextTab, Command::PreviousTab]));
        for command in pressed {
            let Some(tabs) = focus.and_then(|group| switchable(&tree.tiles, group)) else {
                return;
            };
            cycle(&mut tree.tiles, tabs, command == Command::NextTab);
            self.collapse.groups = geometry::groups(tree);
            self.collapse.sync(self.folded_tabs);
            *focus = self
                .collapse
                .groups
                .iter()
                .map(|group| group.tile)
                .filter(|&tile| !self.collapse.folded(tile))
                .find(|&tile| ancestors(&tree.tiles, tile).any(|id| id == tabs))
                .or_else(|| self.focused_group(tree.id()));
            self.apply_widget_focus(ui, *focus);
            ui.ctx().request_repaint();
        }
    }
}

/// `tile` and the containers around it, innermost first.
fn ancestors(tiles: &Tiles<Pane>, tile: TileId) -> impl Iterator<Item = TileId> {
    std::iter::successors(Some(tile), |&tile| tiles.parent_of(tile))
}

/// The group, or the nearest tabs around it when it has one tab: from a split inside a tab
/// there would be no way back to the other tabs.
fn switchable(tiles: &Tiles<Pane>, group: TileId) -> Option<TileId> {
    ancestors(tiles, group).find(|&tile| {
        let Some(Container::Tabs(tabs)) = tiles.get_container(tile) else {
            return false;
        };
        let visible = |child: &&TileId| tiles.is_visible_in_layout(**child);
        tabs.children.iter().filter(visible).count() > 1
    })
}

fn cycle(tiles: &mut Tiles<Pane>, id: TileId, forward: bool) {
    // `cycle_active` reads the tiles while it changes the container.
    let Some(mut tile) = tiles.remove(id) else {
        return;
    };
    if let Tile::Container(Container::Tabs(tabs)) = &mut tile {
        tabs.cycle_active(tiles, forward);
    }
    tiles.insert(id, tile);
}
