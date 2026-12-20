//! Panes listed outside the layout, `repl.ui` windows and plug-in editors: the list
//! decides which exist, the layout where.
use super::{Float, Layout, Pane, Panes, Window, plugin_ui::PluginUis};
use crate::script_ui::surface;
use eframe::egui;
use egui_tiles::{Tile, Tree};

impl Layout {
    /// Drops the panes whose window or editor is gone and puts a newly shown one in its
    /// own OS window, a surface where it last was. One shown again keeps its place.
    pub(super) fn sync(&mut self, windows: &[Window], plugin_uis: &PluginUis) {
        let surfaces = surface::ids();
        let shown = |pane: &Pane| match pane {
            Pane::Script(id) => windows.iter().any(|window| &window.id == id),
            Pane::Surface(id) => surfaces.contains(id),
            Pane::PluginUi(instance) => plugin_uis.contains(*instance),
            _ => true,
        };
        let drop = |tree: &mut Tree<Pane>| {
            let gone: Vec<_> = (tree.tiles.iter())
                .filter(|(_, tile)| matches!(tile, Tile::Pane(pane) if !shown(pane)))
                .map(|(id, _)| *id)
                .collect();
            for tile in gone {
                tree.remove_recursively(tile);
            }
        };
        drop(&mut self.tree);
        for float in &mut self.floating {
            drop(&mut float.tree);
        }
        self.floating.retain(|float| !float.panes().is_empty());
        let floating = self.floating_panes();
        let panes = windows
            .iter()
            .map(|window| Pane::Script(window.id.clone()))
            .chain(surfaces.into_iter().map(Pane::Surface))
            .chain(plugin_uis.instances().map(Pane::PluginUi));
        for pane in panes {
            if !floating.contains(&pane) && self.tree.tiles.find_pane(&pane).is_none() {
                match pane {
                    Pane::Surface(id) => self.open_surface(id),
                    pane => self.open_window(Float::single(pane)),
                }
            }
        }
    }
}

impl Panes<'_> {
    pub(super) fn surface(&mut self, ui: &mut egui::Ui, id: &str) {
        let close = |input: &mut egui::InputState| {
            input.focused && crate::keybinds::consume(input, crate::keybinds::Command::CloseWindow)
        };
        if self.in_float() && ui.input_mut(close) {
            surface::close(id);
            return;
        }
        let accepts_input = !self.preparing
            && self
                .editor
                .control
                .as_ref()
                .is_some_and(|control| control.ready && !control.stopping);
        surface::draw(ui, id, accepts_input);
    }
    /// The widgets of a script window, while the engine can answer them.
    pub(super) fn script(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(window) = self.windows.iter().find(|window| window.id == id) else {
            return;
        };
        let editor = &mut *self.editor;
        let control = editor
            .control
            .as_mut()
            .filter(|control| control.ready && !control.stopping && !self.preparing);
        if let Some(control) = control {
            let renderer = &mut editor.script_ui;
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| renderer.contents(ui, window, control, |_, _| {}));
        }
    }

    /// Removes a transient pane from its list; the next frame's `sync` drops the pane.
    pub(super) fn close(&mut self, pane: &Pane) {
        match pane {
            Pane::Surface(id) => surface::close(id),
            Pane::PluginUi(instance) => self.editor.plugin_uis.close(*instance),
            Pane::Script(id) => {
                if let Some(window) = self.windows.iter().find(|window| &window.id == id) {
                    crate::script_ui::close(window);
                }
            }
            _ => {}
        }
    }
}
