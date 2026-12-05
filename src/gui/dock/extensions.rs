use super::{Float, Layout, Pane};
use crate::extension::{EFFECT_COMPARISONS, EFFECT_DIFF_INSTANCE, SIGNAL_GRAPH};
use crate::extension::{MASCOT, TRACK_SCALES, VOICEVOX};
use crate::script_ui::{ExtensionAction, ExtensionInput};
use eframe::egui;
use eframe::egui::Rect;
use egui_tiles::{Container, Grid, GridLayout, LinearDir, Tile, TileId, Tiles, Tree};
use std::collections::HashSet;

#[cfg(test)]
#[path = "track_scales_project_test.rs"]
mod track_scales_project_test;

impl Pane {
    pub(super) fn is_closable_extension(&self) -> bool {
        self.extension()
            .is_some_and(|(view, instance)| crate::extension::is_pane_closable(view, instance))
    }

    pub(super) fn extension(&self) -> Option<(&str, Option<&str>)> {
        match self {
            Self::Extension(name) => Some((name, None)),
            Self::ExtensionInstance { name, id } => Some((name, Some(id))),
            _ => None,
        }
    }

    pub(super) fn is_effect_diff(&self) -> bool {
        self.extension().is_some_and(|(view, instance)| {
            instance == Some(EFFECT_DIFF_INSTANCE) && EFFECT_COMPARISONS.contains(&view)
        })
    }
}

impl Layout {
    pub(super) fn focus_signal_flow(&mut self, ctx: &egui::Context) {
        let (tree, tile, viewport) = if let Some(tile) = extension_anchor(&self.tree, SIGNAL_GRAPH)
        {
            (&mut self.tree, tile, egui::ViewportId::ROOT)
        } else if let Some((window, tile)) = self.floating.iter_mut().find_map(|window| {
            let tile = extension_anchor(&window.tree, SIGNAL_GRAPH)?;
            Some((window, tile))
        }) {
            (&mut window.tree, tile, window.id)
        } else {
            return;
        };
        let Some(Tile::Pane(pane)) = tree.tiles.get(tile) else {
            return;
        };
        self.folded_tabs.retain(|group| !group.contains(pane));
        reveal(tree, tile);
        ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
    }

    pub(in crate::gui) fn open_effect_comparisons(&mut self) {
        let panes = EFFECT_COMPARISONS.map(|name| Pane::ExtensionInstance {
            name: name.into(),
            id: EFFECT_DIFF_INSTANCE.into(),
        });
        let id = panes[0].viewport();
        self.folded_tabs
            .retain(|group| panes.iter().all(|pane| !group.contains(pane)));
        if let Some(window) = self.floating.iter_mut().find(|window| {
            window.id == id
                && window.tree.root.is_some_and(|root| {
                    matches!(
                        window.tree.tiles.get_container(root),
                        Some(Container::Grid(_))
                    )
                })
                && panes
                    .iter()
                    .all(|pane| window.tree.tiles.find_pane(pane).is_some())
        }) {
            if let Some(Tile::Container(Container::Grid(grid))) = window
                .tree
                .root
                .and_then(|root| window.tree.tiles.get_mut(root))
            {
                grid.layout = GridLayout::Columns(2);
            }
            let tiles = panes
                .each_ref()
                .map(|pane| window.tree.tiles.find_pane(pane).unwrap());
            for tile in tiles {
                reveal(&mut window.tree, tile);
            }
            let active = window.tree.active_tiles();
            if tiles.iter().all(|tile| active.contains(tile)) {
                self.fresh.push(id);
                return;
            }
        }
        for name in EFFECT_COMPARISONS {
            self.close_extension(name, Some(EFFECT_DIFF_INSTANCE));
        }
        let mut tiles = Tiles::default();
        let tabs = panes.map(|pane| {
            let child = tiles.insert_pane(pane);
            tiles.insert_tab_tile(vec![child])
        });
        let mut grid = Grid::new(tabs.to_vec());
        grid.layout = GridLayout::Columns(2);
        let root = tiles.insert_container(grid);
        self.floating.push(Float {
            id,
            tree: Tree::new(Float::tree_id(id), root, tiles),
        });
        self.fresh.push(id);
    }

    pub(in crate::gui) fn open_requested_extensions(
        &mut self,
    ) -> Vec<(String, String, ExtensionInput)> {
        let mut selections = Vec::new();
        // The actions come from the cells run since the last frame: the panes they open
        // stack below the first, in the order they were asked for.
        let mut previous = None;
        for action in crate::script_ui::take_extension_actions() {
            match action {
                ExtensionAction::Open(request) => {
                    previous = self.open_beside(
                        &request.view,
                        &request.instance,
                        request.input.is_some(),
                        previous.take(),
                    );
                    if let Some(input) = request.input {
                        selections.push((request.view, request.instance, input));
                    }
                }
                ExtensionAction::Close { view, instance } => {
                    self.close_extension(&view, instance.as_deref());
                    selections.retain(|(name, id, _)| {
                        *name != view || Some(id.as_str()) != instance.as_deref()
                    });
                }
            }
        }
        selections
    }

    fn close_extension(&mut self, view: &str, instance: Option<&str>) {
        let pane = match instance {
            Some(id) => Pane::ExtensionInstance {
                name: view.into(),
                id: id.into(),
            },
            None => Pane::Extension(view.into()),
        };
        if !pane.is_closable_extension() {
            return;
        }
        for tree in self.trees_mut() {
            if let Some(id) = tree.tiles.find_pane(&pane) {
                tree.remove_recursively(id);
            }
        }
        self.floating.retain(|float| !float.panes().is_empty());
    }

    pub(super) fn open_extension(&mut self, name: &str, id: &str, with_input: bool) {
        self.open_beside(name, id, with_input, None);
    }

    /// Opens the pane as `open_extension` does. A pane with no place yet goes below
    /// `previous`, or beside the active tabs when there is none. Returns the pane shown.
    fn open_beside(
        &mut self,
        name: &str,
        id: &str,
        with_input: bool,
        previous: Option<Pane>,
    ) -> Option<Pane> {
        if matches!(name, TRACK_SCALES | SIGNAL_GRAPH | MASCOT | VOICEVOX) {
            if let Some((tree, tile)) = self
                .trees_mut()
                .find_map(|tree| extension_anchor(tree, name).map(|tile| (tree, tile)))
            {
                reveal(tree, tile);
                return shown(tree, tile);
            }
        }
        let pane = Pane::ExtensionInstance {
            name: name.into(),
            id: id.into(),
        };
        if let Some((tree, tile)) = self
            .trees_mut()
            .find_map(|tree| tree.tiles.find_pane(&pane).map(|tile| (tree, tile)))
        {
            if with_input {
                reveal(tree, tile);
            }
            return shown(tree, tile);
        }
        if with_input
            && !self
                .extension_instances()
                .iter()
                .any(|(view, instance)| *view == name && instance.is_some())
        {
            let default_pane = Pane::Extension(name.into());
            if let Some((tree, tile)) = self
                .trees_mut()
                .find_map(|tree| tree.tiles.find_pane(&default_pane).map(|tile| (tree, tile)))
            {
                *tree.tiles.get_mut(tile).unwrap() = Tile::Pane(pane);
                reveal(tree, tile);
                return shown(tree, tile);
            }
        }
        let same_view = self
            .trees_mut()
            .find_map(|tree| extension_anchor(tree, name).map(|anchor| (tree, anchor)));
        if let Some((tree, anchor)) = same_view {
            let area = tree.tiles.rect(anchor);
            split_beside(tree, anchor, pane.clone(), area);
            return Some(pane);
        }
        if let Some(before) = previous {
            let target = self
                .trees_mut()
                .find_map(|tree| tree.tiles.find_pane(&before).map(|tile| (tree, tile)));
            if let Some((tree, tile)) = target {
                stack_below(tree, tile, pane.clone());
                return Some(pane);
            }
        }
        match self.target() {
            Some(tabs) => {
                let area = self.tree.tiles.rect(tabs).or(self.area);
                split_beside(&mut self.tree, tabs, pane.clone(), area);
            }
            None => self.dock(pane.clone()),
        }
        Some(pane)
    }

    fn trees_mut(&mut self) -> impl Iterator<Item = &mut Tree<Pane>> {
        std::iter::once(&mut self.tree)
            .chain(self.floating.iter_mut().map(|window| &mut window.tree))
    }

    pub(super) fn has_extension_pane(&self, name: &str) -> bool {
        extension_anchor(&self.tree, name).is_some()
            || self
                .floating
                .iter()
                .any(|window| extension_anchor(&window.tree, name).is_some())
    }

    pub(in crate::gui) fn extension_instances(&self) -> HashSet<(&str, Option<&str>)> {
        std::iter::once(&self.tree)
            .chain(self.floating.iter().map(|window| &window.tree))
            .flat_map(|tree| tree.tiles.iter())
            .filter_map(|(_, tile)| match tile {
                Tile::Pane(pane) => pane.extension(),
                _ => None,
            })
            .collect()
    }
}

fn extension_anchor(tree: &Tree<Pane>, name: &str) -> Option<TileId> {
    tree.tiles
        .iter()
        .filter_map(|(tile, entry)| match entry {
            Tile::Pane(pane) => {
                let (view, id) = pane.extension()?;
                (view == name).then_some((id.is_some(), *tile))
            }
            _ => None,
        })
        .min_by_key(|&(named, tile)| (named, tile.0))
        .map(|(_, tile)| tile)
}

/// The pane at `tile`.
fn shown(tree: &Tree<Pane>, tile: TileId) -> Option<Pane> {
    match tree.tiles.get(tile) {
        Some(Tile::Pane(pane)) => Some(pane.clone()),
        _ => None,
    }
}

/// Splits `anchor`'s place, of `area`, along its longer side (side by side when it is
/// unknown) and puts `pane` in the right or lower half.
fn split_beside(tree: &mut Tree<Pane>, anchor: TileId, pane: Pane, area: Option<Rect>) {
    reveal(tree, anchor);
    let tiles = &mut tree.tiles;
    let beside = tabs_of(tiles, anchor);
    let parent = tiles.parent_of(beside);
    let child = tiles.insert_pane(pane);
    let tabs = tiles.insert_tab_tile(vec![child]);
    let wide = area.is_none_or(|area| area.width() >= area.height());
    let split = if wide {
        tiles.insert_horizontal_tile(vec![beside, tabs])
    } else {
        tiles.insert_vertical_tile(vec![beside, tabs])
    };
    if let Some(Tile::Container(container)) = parent.and_then(|id| tiles.get_mut(id)) {
        let replaced = container.replace_child(beside, split);
        debug_assert!(replaced.is_some());
    } else {
        tree.root = Some(split);
    }
}

/// Puts `pane` in tabs of its own below `anchor`'s tabs, in the column they are in or
/// in a new one; every tabs in the column has the same height.
fn stack_below(tree: &mut Tree<Pane>, anchor: TileId, pane: Pane) {
    let tiles = &mut tree.tiles;
    let above = tabs_of(tiles, anchor);
    let parent = tiles.parent_of(above);
    let child = tiles.insert_pane(pane);
    let tabs = tiles.insert_tab_tile(vec![child]);
    if let Some(Tile::Container(Container::Linear(column))) =
        parent.and_then(|id| tiles.get_mut(id))
    {
        if column.dir == LinearDir::Vertical {
            let index = column.children.iter().position(|&id| id == above).unwrap();
            column.children.insert(index + 1, tabs);
            return;
        }
    }
    let column = tiles.insert_vertical_tile(vec![above, tabs]);
    if let Some(Tile::Container(container)) = parent.and_then(|id| tiles.get_mut(id)) {
        let replaced = container.replace_child(above, column);
        debug_assert!(replaced.is_some());
    } else {
        tree.root = Some(column);
    }
}

/// The tabs container `tile` is a tab of, or `tile` itself.
fn tabs_of(tiles: &Tiles<Pane>, tile: TileId) -> TileId {
    tiles
        .parent_of(tile)
        .filter(|&id| matches!(tiles.get(id), Some(Tile::Container(Container::Tabs(_)))))
        .unwrap_or(tile)
}

pub(super) fn reveal(tree: &mut Tree<Pane>, mut visible: TileId) {
    while let Some(parent) = tree.tiles.parent_of(visible) {
        if let Some(Tile::Container(Container::Tabs(tabs))) = tree.tiles.get_mut(parent) {
            tabs.set_active(visible);
        }
        visible = parent;
    }
}

#[cfg(test)]
#[path = "extensions_tests.rs"]
mod tests;
