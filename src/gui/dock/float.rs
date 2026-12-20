//! Panes outside the main tree, in the trees of OS windows; each window is an immediate
//! viewport (an OS window under eframe; an embedded `egui::Window` in a headless
//! `Context`).
use super::{Float, Labels, Layout, Pane, Panes, Window};
use eframe::egui;
use egui_tiles::{Container, Tile, TileId};

pub(super) enum WindowAction {
    Dock(egui::ViewportId),
    CloseEffectDiff(egui::ViewportId),
}

impl Pane {
    pub(super) fn viewport(&self) -> egui::ViewportId {
        egui::ViewportId::from_hash_of(("dock", self))
    }

    /// Inner size of the pane's own window; a script window gets a row for its button
    /// and one per widget.
    fn window_size(&self, panes: &Panes<'_>, pixels_per_point: f32) -> egui::Vec2 {
        let height = match self {
            Pane::Editor => 760.0,
            Pane::Main => 150.0,
            Pane::Timeline => 400.0,
            Pane::Console => 220.0,
            Pane::Extension(_) | Pane::ExtensionInstance { .. } => 150.0,
            Pane::Scope => 170.0,
            Pane::Log => 200.0,
            Pane::Reference => 300.0,
            Pane::PluginUi(instance) => {
                return (panes
                    .editor
                    .plugin_uis
                    .window_size(*instance, pixels_per_point))
                .unwrap_or(egui::vec2(620.0, 600.0));
            }
            Pane::Surface(id) => {
                return crate::script_ui::surface::size(id).unwrap_or(egui::vec2(620.0, 600.0));
            }
            Pane::Script(id) => {
                let widgets = panes
                    .windows
                    .iter()
                    .find(|window| &window.id == id)
                    .map_or(0, |window| window.widgets.len());
                (40.0 + 24.0 * (widgets + 1) as f32).min(600.0)
            }
        };
        let width = match self {
            Pane::Editor => 630.0,
            Pane::Script(_) => 420.0,
            _ => 620.0,
        };
        egui::vec2(width, height)
    }
}

impl Layout {
    /// Remembers the tabs container holding the pane tile the user clicked.
    pub(super) fn touch(&mut self, tile: TileId) {
        self.active = self.tree.tiles.parent_of(tile);
    }

    /// Moves the pane of `tile` out of the tree into its own window.
    pub(super) fn float(&mut self, tile: TileId) {
        if let Some(Tile::Pane(pane)) = self.tree.tiles.get(tile) {
            let float = Float::single(pane.clone());
            self.tree.remove_recursively(tile);
            self.open_window(float);
        }
    }

    /// Adds an OS window, which the next frame brings to the front.
    pub(super) fn open_window(&mut self, float: Float) {
        self.fresh.push(float.id);
        self.floating.push(float);
    }

    /// Puts every pane of window `id` back in the tree; the window's last place is kept
    /// for the next window with its id.
    pub(super) fn dock_window(&mut self, id: egui::ViewportId) {
        if let Some(window) = self.take_window(id) {
            for pane in window.panes() {
                self.dock(pane);
            }
        }
    }

    pub(super) fn close_effect_diff_window(&mut self, id: egui::ViewportId, ctx: &egui::Context) {
        if let Some(window) = self.take_window(id) {
            for pane in window
                .panes()
                .into_iter()
                .filter(|pane| !pane.is_effect_diff())
            {
                self.dock(pane);
            }
            self.focus_signal_flow(ctx);
        }
    }

    fn take_window(&mut self, id: egui::ViewportId) -> Option<Float> {
        let index = self.floating.iter().position(|float| float.id == id)?;
        if let Some(rect) = self.seen.remove(&id) {
            self.placed.insert(id, rect);
        }
        Some(self.floating.remove(index))
    }

    /// Puts a pane as the active tab of the active tabs container.
    pub(super) fn dock(&mut self, pane: Pane) {
        let target = self.target();
        let tiles = &mut self.tree.tiles;
        let child = tiles.insert_pane(pane);
        if let Some(Tile::Container(Container::Tabs(tabs))) = target.and_then(|t| tiles.get_mut(t))
        {
            tabs.add_child(child);
            tabs.set_active(child);
            return;
        }
        let children = self.tree.root.into_iter().chain([child]).collect();
        let root = tiles.insert_tab_tile(children);
        if let Some(Tile::Container(Container::Tabs(tabs))) = tiles.get_mut(root) {
            tabs.set_active(child);
        }
        self.tree.root = Some(root);
    }

    /// The last clicked tabs container if it is still there, else main's, else any.
    pub(super) fn target(&self) -> Option<TileId> {
        let tiles = &self.tree.tiles;
        let tabs =
            |id: &TileId| matches!(tiles.get(*id), Some(Tile::Container(Container::Tabs(_))));
        let main = tiles
            .find_pane(&Pane::Main)
            .and_then(|main| tiles.parent_of(main));
        self.active
            .filter(tabs)
            .or(main.filter(tabs))
            .or_else(|| tiles.iter().map(|(id, _)| *id).find(tabs))
    }
}

impl Float {
    /// The window title: its panes' titles.
    fn title(&self, windows: &[Window], labels: &Labels) -> String {
        let titles: Vec<_> = (self.panes().iter())
            .map(|pane| pane.title(windows, labels))
            .collect();
        titles.join(" / ")
    }

    /// Inner size of a new window: its pane's, or one that fits a few panes.
    fn size(&self, panes: &Panes<'_>, pixels_per_point: f32) -> egui::Vec2 {
        match &self.panes()[..] {
            [pane] => pane.window_size(panes, pixels_per_point),
            panes if panes.iter().all(Pane::is_effect_diff) => egui::Vec2::splat(620.0),
            _ => egui::vec2(620.0, 600.0),
        }
    }
}

impl Panes<'_> {
    /// Draws every OS window and returns its close or dock action. Transient
    /// panes are closed where they are listed. The `fresh` windows are brought to the front: a
    /// window opened by a cell run from the keyboard otherwise opens behind the main
    /// window.
    pub(super) fn windows(
        &mut self,
        ctx: &egui::Context,
        layout: &mut Layout,
        fresh: &[egui::ViewportId],
    ) -> Vec<WindowAction> {
        let mut actions = vec![];
        let mut titles = vec![];
        let previewing = self.editor.layout_picker.active();
        // The picker keeps focus when a different layout opens new OS windows.
        let opening_preview_windows = previewing && layout.main_hold == super::MAIN_HOLD - 1;
        let Layout {
            floating,
            placed,
            seen: seen_rects,
            resolved,
            ..
        } = layout;
        for float in floating.iter_mut() {
            let id = float.id;
            let had_effect_diff = float.panes().iter().any(Pane::is_effect_diff);
            if fresh.contains(&id) {
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
            }
            let title = float.title(&self.windows, &self.labels);
            let placed = placed.get(&id);
            let size =
                placed.map_or_else(|| float.size(self, ctx.pixels_per_point()), |r| r.size());
            let mut builder = egui::ViewportBuilder::default()
                .with_title(title.clone())
                .with_inner_size(size);
            if opening_preview_windows {
                builder = builder.with_active(false);
            }
            if let Some(rect) = placed {
                builder = builder.with_position(rect.min);
            } else if matches!(&float.panes()[..], [Pane::Surface(_)])
                && ctx.input(|input| {
                    input
                        .viewport()
                        .monitor_size
                        .is_some_and(|monitor| size.x >= monitor.x || size.y >= monitor.y)
                })
            {
                builder = builder.with_maximized(true);
            }
            let outer = resolved.get(&id).copied();
            let mut seen = None;
            let mut closed = false;
            self.window = id;
            let docked = ctx.show_viewport_immediate(id, builder, |ui, class| {
                let mut docked = false;
                let mut contents = |ui: &mut egui::Ui| {
                    if previewing {
                        ui.visuals_mut().disabled_alpha = 1.0;
                        ui.disable();
                    }
                    docked = ui.button(crate::i18n::t("pane_dock")).clicked();
                    self.draw_tree(&mut float.tree, ui, true);
                };
                if class == egui::ViewportClass::EmbeddedWindow {
                    contents(ui);
                } else {
                    egui::CentralPanel::default().show(ui, contents);
                    if let Some(outer) = outer {
                        super::monitor::apply(ui.ctx(), &title, outer);
                    }
                    let viewport = ui.input(|input| input.viewport().clone());
                    closed = viewport.close_requested();
                    if closed && previewing {
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                        closed = false;
                    }
                    if let (Some(outer), Some(inner)) = (viewport.outer_rect, viewport.inner_rect) {
                        seen = Some(egui::Rect::from_min_size(outer.min, inner.size()));
                    }
                }
                self.editor.plugin_uis.finish_float(ui.ctx(), id, &title);
                docked
            });
            self.window = egui::ViewportId::ROOT;
            titles.push(title);
            if let Some(rect) = seen {
                seen_rects.insert(id, rect);
            }
            let panes = float.panes();
            if closed {
                panes
                    .iter()
                    .filter(|pane| pane.is_transient())
                    .for_each(|p| self.close(p));
            }
            if had_effect_diff && (closed || panes.is_empty()) {
                actions.push(WindowAction::CloseEffectDiff(id));
            } else if docked || (closed && !panes.iter().all(Pane::is_transient)) {
                actions.push(WindowAction::Dock(id));
            }
        }
        super::owner::own(super::super::TITLE, &titles);
        actions
    }
}
