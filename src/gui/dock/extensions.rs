use super::{Float, Layout, Pane};
use crate::extension::{EFFECT_COMPARISONS, EFFECT_DIFF_INSTANCE, SIGNAL_GRAPH};
use crate::script_ui::{ExtensionAction, ExtensionInput};
use eframe::egui;
use egui_tiles::{Container, Grid, GridLayout, Tile, TileId, Tiles, Tree};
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
        for action in crate::script_ui::take_extension_actions() {
            match action {
                ExtensionAction::Open(request) => {
                    self.open_extension(&request.view, &request.instance, request.input.is_some());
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

    fn open_extension(&mut self, name: &str, id: &str, with_input: bool) {
        if matches!(name, crate::extension::TRACK_SCALES | SIGNAL_GRAPH) {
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

#[cfg(test)]
mod tests {
    use super::super::{
        collapse::saved,
        harness::{Harness, DEFAULT},
    };
    use super::*;
    use crate::script_ui;
    use eframe::egui::{vec2, PointerButton};
    use serde_json::json;

    #[test]
    fn scripts_list_and_close_closable_extension_panes_in_both_trees() {
        let spectrum = "builtin/spectrum";
        let scope = "builtin/scope";
        let enabled = [spectrum.into(), scope.into(), SIGNAL_GRAPH.into()];
        let mut layout =
            super::super::file::read("[[window]]\nview = 'builtin/signal-graph'", &enabled)
                .unwrap();
        layout.open_extension(spectrum, "second", false);
        layout.open_extension(scope, "second", false);
        let floating = Pane::ExtensionInstance {
            name: scope.into(),
            id: "second".into(),
        };
        layout.float(layout.tree.tiles.find_pane(&floating).unwrap());
        assert_eq!(
            layout.floating_panes(),
            [Pane::Extension(SIGNAL_GRAPH.into()), floating]
        );

        script_ui::enable(true);
        script_ui::set_extension_panes(layout.extension_instances());
        let list = || script_ui::dispatch("ui.listExtensionPanes", &json!({})).unwrap();
        let close = |view, instance: Option<&str>| {
            script_ui::dispatch(
                "ui.closeExtension",
                &json!({"view": view, "instance": instance}),
            )
            .unwrap();
        };
        assert_eq!(
            list(),
            json!([
                {"view": scope, "instance": null, "closable": false},
                {"view": scope, "instance": "second", "closable": true},
                {"view": SIGNAL_GRAPH, "instance": null, "closable": true},
                {"view": spectrum, "instance": null, "closable": false},
                {"view": spectrum, "instance": "second", "closable": true},
            ])
        );
        close(spectrum, Some("second"));
        close(SIGNAL_GRAPH, None);
        layout.open_requested_extensions();
        assert_eq!(
            layout.extension_instances(),
            HashSet::from([(spectrum, None), (scope, None), (scope, Some("second"))])
        );
        close(scope, Some("second"));
        close(scope, Some("second"));
        close(scope, None);
        layout.open_requested_extensions();
        script_ui::set_extension_panes(layout.extension_instances());
        assert_eq!(
            list(),
            json!([
                {"view": scope, "instance": null, "closable": false},
                {"view": spectrum, "instance": null, "closable": false},
            ])
        );
        assert!(layout.floating.is_empty());
        assert!(layout.tree.tiles.find_pane(&Pane::Editor).is_some());
        script_ui::enable(false);
    }

    #[test]
    fn opening_signal_graph_reuses_the_projects_pane() {
        let enabled = [SIGNAL_GRAPH.to_owned()];
        let mut layout = super::super::initial(&enabled);
        assert!(layout.extension_instances().is_empty());
        layout.dock(Pane::Extension(SIGNAL_GRAPH.into()));
        layout.open_extension(SIGNAL_GRAPH, "signal-graph", false);
        assert_eq!(
            layout.extension_instances(),
            HashSet::from([(SIGNAL_GRAPH, None)])
        );

        let mut layout = super::super::initial(&enabled);
        layout.open_extension(SIGNAL_GRAPH, "signal-graph", false);
        layout.open_extension(SIGNAL_GRAPH, "second", false);
        assert_eq!(
            layout.extension_instances(),
            HashSet::from([(SIGNAL_GRAPH, Some("signal-graph"))])
        );
    }

    #[test]
    fn closing_effect_comparison_reveals_signal_flow_in_its_window() {
        thread_local! {
            static CLOSE: std::cell::Cell<Option<egui::ViewportId>> = const { std::cell::Cell::new(None) };
        }
        egui::Context::set_immediate_viewport_renderer(|ctx, viewport| {
            let id = viewport.ids.this;
            let mut info = egui::ViewportInfo::default();
            if CLOSE.get() == Some(id) {
                info.events.push(egui::ViewportEvent::Close);
                CLOSE.set(None);
            }
            let input = egui::RawInput {
                viewport_id: id,
                viewports: [(id, info)].into_iter().collect(),
                ..Default::default()
            };
            let mut contents = viewport.viewport_ui_cb;
            ctx.run_ui(input, |ui| contents(ui))
                .drop_without_applying_deltas();
        });
        for floating in [false, true] {
            let graph = Pane::Extension(SIGNAL_GRAPH.into());
            let mut harness = Harness::with_extensions(&[SIGNAL_GRAPH.into()]);
            harness.ctx.set_embed_viewports(false);
            let layout = &mut harness.editor.layout;
            layout.dock(graph.clone());
            let tile = layout.tree.tiles.find_pane(&graph).unwrap();
            let expected_viewport = if floating {
                layout.float(tile);
                graph.viewport()
            } else {
                layout.dock(Pane::Extension(crate::extension::SPECTRUM.into()));
                assert!(!layout.tree.active_tiles().contains(&tile));
                egui::ViewportId::ROOT
            };
            layout.open_effect_comparisons();
            let comparison = layout.floating.last().unwrap().id;
            harness.settle(DEFAULT);
            harness.commands.clear();
            CLOSE.set(Some(comparison));
            harness.frame(DEFAULT, vec![]);
            assert!(CLOSE.get().is_none());
            let layout = &harness.editor.layout;
            assert!(!layout.floating.iter().any(|window| window.id == comparison));
            assert!(layout
                .extension_instances()
                .iter()
                .all(|(_, id)| *id != Some(EFFECT_DIFF_INSTANCE)));
            let tree = if floating {
                &layout.floating[0].tree
            } else {
                &layout.tree
            };
            assert!(tree
                .active_tiles()
                .contains(&tree.tiles.find_pane(&graph).unwrap()));
            assert!(harness
                .commands
                .contains(&(expected_viewport, egui::ViewportCommand::Focus)));
        }
    }

    #[test]
    fn closing_signal_graph_stays_closed_in_the_saved_layout() {
        let enabled = [SIGNAL_GRAPH.to_owned()];
        let pane = Pane::Extension(SIGNAL_GRAPH.into());
        let mut harness = Harness::with_extensions(&enabled);
        harness.editor.layout.dock(pane.clone());
        harness.settle(DEFAULT);
        assert!(harness.in_tree(&pane));

        let tab = harness.text(crate::extension::title(SIGNAL_GRAPH)).unwrap();
        // egui_tiles places the 12px close button 4px after the tab title.
        harness.click(tab.right_center() + vec2(10.0, 0.0), PointerButton::Primary);
        assert!(!harness.in_tree(&pane));

        let text = saved::write(&harness.editor.layout);
        let mut restored = saved::read(&text, &enabled).unwrap();
        assert!(restored.extension_instances().is_empty());
        restored.open_extension(SIGNAL_GRAPH, "signal-graph", false);
        let reopened = saved::read(&saved::write(&restored), &enabled).unwrap();
        assert_eq!(
            reopened.extension_instances(),
            HashSet::from([(SIGNAL_GRAPH, Some("signal-graph"))])
        );
    }
}
