use super::{Layout, Pane};
use crate::script_ui::ExtensionInput;
use egui_tiles::{Container, Tile, TileId, Tree};
use std::collections::HashSet;

#[cfg(test)]
#[path = "track_scales_project_test.rs"]
mod track_scales_project_test;

impl Pane {
    pub(super) fn extension(&self) -> Option<(&str, Option<&str>)> {
        match self {
            Self::Extension(name) => Some((name, None)),
            Self::ExtensionInstance { name, id } => Some((name, Some(id))),
            _ => None,
        }
    }
}

impl Layout {
    pub(in crate::gui) fn open_requested_extensions(
        &mut self,
    ) -> Vec<(String, String, ExtensionInput)> {
        let mut selections = Vec::new();
        for request in crate::script_ui::take_extension_requests() {
            self.open_extension(&request.view, &request.instance, request.input.is_some());
            if let Some(input) = request.input {
                selections.push((request.view, request.instance, input));
            }
        }
        selections
    }

    fn open_extension(&mut self, name: &str, id: &str, with_input: bool) {
        if name == crate::extension::TRACK_SCALES {
            if let Some((tree, tile)) = self
                .trees_mut()
                .find_map(|tree| extension_anchor(tree, name).map(|tile| (tree, tile)))
            {
                reveal(tree, tile);
                return;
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
            return;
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
                return;
            }
        }
        let target = self
            .trees_mut()
            .find_map(|tree| extension_anchor(tree, name).map(|anchor| (tree, anchor)));
        if let Some((tree, anchor)) = target {
            split_beside(tree, anchor, pane);
        } else {
            self.dock(pane);
        }
    }

    fn trees_mut(&mut self) -> impl Iterator<Item = &mut Tree<Pane>> {
        std::iter::once(&mut self.tree)
            .chain(self.floating.iter_mut().map(|window| &mut window.tree))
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

fn split_beside(tree: &mut Tree<Pane>, anchor: TileId, pane: Pane) {
    reveal(tree, anchor);
    let tiles = &mut tree.tiles;
    let beside = tiles
        .parent_of(anchor)
        .filter(|&id| matches!(tiles.get(id), Some(Tile::Container(Container::Tabs(_)))))
        .unwrap_or(anchor);
    let parent = tiles.parent_of(beside);
    let child = tiles.insert_pane(pane);
    let tabs = tiles.insert_tab_tile(vec![child]);
    let split = tiles.insert_horizontal_tile(vec![beside, tabs]);
    if let Some(Tile::Container(container)) = parent.and_then(|id| tiles.get_mut(id)) {
        let replaced = container.replace_child(beside, split);
        debug_assert!(replaced.is_some());
    } else {
        tree.root = Some(split);
    }
}

fn reveal(tree: &mut Tree<Pane>, mut visible: TileId) {
    while let Some(parent) = tree.tiles.parent_of(visible) {
        if let Some(Tile::Container(Container::Tabs(tabs))) = tree.tiles.get_mut(parent) {
            tabs.set_active(visible);
        }
        visible = parent;
    }
}
