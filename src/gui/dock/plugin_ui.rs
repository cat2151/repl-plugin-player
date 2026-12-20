//! Plug-in editors as panes: the host decides which exist, the layout where.
mod container;
pub(super) mod place;

use super::{Layout, Pane};
use crate::{control::plugin_ui::PluginUi, gui::Editor};
use eframe::egui;

/// What an OS window has around its only pane: margins, the dock button and the tab bar.
const CHROME: egui::Vec2 = egui::vec2(16.0, 64.0);

#[derive(Default)]
pub(in crate::gui) struct PluginUis {
    open: Vec<PluginUi>,
    /// The editors `showUI` was called for since the list before.
    asked: Vec<i32>,
    /// The ones of them already brought to the front in this frame.
    placed: Vec<i32>,
    /// The editors whose pane was closed, until the engine hides them.
    closed: Vec<i32>,
    /// What the panes drawn so far in this frame left for their editors.
    rooms: Vec<place::Room>,
    /// The windows in which a tab is being dragged.
    pub(super) dragging: std::collections::HashSet<egui::ViewportId>,
    containers: container::Containers,
}

impl PluginUis {
    pub(super) fn update(&mut self, open: &[PluginUi]) {
        let known = |ui: &PluginUi| {
            let serial = |old: &PluginUi| (old.instance, old.show_serial);
            self.open.iter().any(|old| serial(old) == serial(ui))
        };
        self.asked = (open.iter().filter(|ui| !known(ui)))
            .map(|ui| ui.instance)
            .collect();
        self.open = open.to_vec();
    }

    pub(super) fn contains(&self, instance: i32) -> bool {
        self.open.iter().any(|ui| ui.instance == instance)
    }

    pub(super) fn instances(&self) -> impl Iterator<Item = i32> + '_ {
        self.open.iter().map(|ui| ui.instance)
    }

    /// Unique among the open editors: the OS windows are found by their titles.
    pub(super) fn title(&self, instance: i32) -> Option<String> {
        let ui = self.open.iter().find(|ui| ui.instance == instance)?;
        let shared = (self.open.iter()).any(|o| o.instance != instance && o.title == ui.title);
        let title = crate::screen_text::mask(&ui.title);
        Some(if shared {
            format!("{title} #{instance}")
        } else {
            title.into_owned()
        })
    }

    /// Inner size of an OS window that shows the whole editor.
    pub(super) fn window_size(&self, instance: i32, pixels_per_point: f32) -> Option<egui::Vec2> {
        let ui = self.open.iter().find(|ui| ui.instance == instance)?;
        let pixels = egui::vec2(ui.width as f32, ui.height as f32);
        Some(pixels / pixels_per_point + CHROME)
    }

    /// The pane is gone; off the list now, the next frame does not open it again.
    pub(super) fn close(&mut self, instance: i32) {
        if self.contains(instance) {
            self.open.retain(|ui| ui.instance != instance);
            self.closed.push(instance);
        }
    }

    /// Closes every editor but the ones the last cells asked for, so a cell can close all
    /// panes and then show one.
    pub(super) fn close_all(&mut self) {
        for instance in self.instances().collect::<Vec<_>>() {
            if !self.placed.contains(&instance) {
                self.close(instance);
            }
        }
    }
}

impl Editor {
    /// Takes the engine's open editors and brings the ones asked for again to the front.
    pub(super) fn place_plugin_uis(&mut self, layout: &mut Layout) {
        if let Some(open) = self.control.as_ref().and_then(|c| c.plugin_uis()) {
            self.plugin_uis.update(open);
        }
        let asked = std::mem::take(&mut self.plugin_uis.asked);
        for &instance in &asked {
            layout.bring_front(&Pane::PluginUi(instance));
        }
        self.plugin_uis.placed = asked;
    }

    pub(super) fn hide_closed_plugin_uis(&mut self) {
        let Some(control) = &mut self.control else {
            return;
        };
        let closed = std::mem::take(&mut self.plugin_uis.closed);
        let results: Vec<_> = (closed.into_iter())
            .map(|instance| control.hide_plugin_ui(instance))
            .collect();
        for error in results.into_iter().filter_map(Result::err) {
            self.error(crate::i18n::t("stage_script"), error);
        }
    }
}

#[cfg(test)]
#[path = "plugin_ui_tests.rs"]
mod tests;
