use super::{Pane, Panes};
use crate::{
    i18n::{render, t},
    keybinds::{Command, consume},
    snippets_ui::filter::Filter,
};
use eframe::egui;
use egui_tiles::{TileId, Tree};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct History {
    queries: HashMap<String, Vec<Pane>>,
    recent: Vec<Pane>,
}

impl History {
    fn record(&mut self, query: &str, pane: &Pane) {
        for list in [
            self.queries.entry(query.into()).or_default(),
            &mut self.recent,
        ] {
            list.retain(|previous| previous != pane);
            list.insert(0, pane.clone());
        }
    }

    fn rank(&self, query: &str, pane: &Pane) -> (u8, usize) {
        if let Some(position) = self
            .queries
            .get(query)
            .and_then(|list| list.iter().position(|p| p == pane))
        {
            return (0, position);
        }
        self.recent
            .iter()
            .position(|p| p == pane)
            .map_or((2, 0), |position| (1, position))
    }
}

pub(super) struct Finder {
    host: egui::Id,
    query: String,
    filter: Filter,
    selected: usize,
    previous_focus: Option<egui::Id>,
}

fn editor_id() -> egui::Id {
    egui::Id::unique("script_text")
}

impl Panes<'_> {
    pub(super) fn editor_tab(
        &mut self,
        tree: &mut Tree<Pane>,
        ui: &egui::Ui,
    ) -> Option<(TileId, bool)> {
        if !ui.is_enabled() {
            return None;
        }
        let reveal = self.editor.pane_collapse.reveal_editor;
        if !reveal && !ui.memory(|memory| memory.has_focus(editor_id())) {
            return None;
        }
        let tab = tree.tiles.find_pane(&Pane::Editor)?;
        if reveal {
            self.editor.pane_collapse.reveal_editor = false;
            tree.make_active(|id, _| id == tab);
            ui.memory_mut(|memory| memory.request_focus(editor_id()));
        }
        Some((tab, reveal))
    }

    pub(super) fn focused_group(&self, host: egui::Id) -> Option<TileId> {
        let remembered = self.editor.pane_collapse.focused.get(&host);
        let open = || {
            self.collapse
                .groups
                .iter()
                .filter(|g| !self.collapse.folded(g.tile))
        };
        open()
            .find(|group| Some(&group.key) == remembered)
            .or_else(|| open().next())
            .map(|group| group.tile)
    }

    fn step_focus(&self, from: Option<TileId>, reverse: bool) -> Option<TileId> {
        let groups = &self.collapse.groups;
        let index = groups.iter().position(|group| Some(group.tile) == from);
        let len = groups.len();
        (1..=len)
            .map(|step| match (index, reverse) {
                (Some(index), false) => (index + step) % len,
                (Some(index), true) => (index + len - step) % len,
                (None, false) => step - 1,
                (None, true) => len - step,
            })
            .map(|i| groups[i].tile)
            .find(|&tile| !self.collapse.folded(tile))
    }

    pub(super) fn focus_widget(&self, ui: &egui::Ui, tile: TileId) {
        self.apply_widget_focus(ui, Some(tile));
    }

    /// The editor, a step sequencer pane, a Pattern Sequencer pane, an event list pane, the
    /// Song pane, the Pattern list pane and a script surface take the focus with their tile.
    pub(super) fn apply_widget_focus(&self, ui: &egui::Ui, tile: Option<TileId>) {
        let group = tile.and_then(|tile| self.collapse.group(tile));
        let widget = group.and_then(|group| match group.active_pane.extension() {
            _ if group.active_is_editor => Some(editor_id()),
            _ if let Pane::Surface(id) = &group.active_pane => {
                Some(crate::script_ui::surface::focus_id(id))
            }
            Some((view, id)) if view == crate::extension::STEP_SEQUENCER => {
                let key = (view.to_owned(), id.map(str::to_owned));
                Some(crate::gui::clip_panes::step_sequencer_focus(&key))
            }
            Some((view, id)) if view == crate::extension::PATTERN_SEQUENCER => {
                let key = (view.to_owned(), id.map(str::to_owned));
                Some(crate::gui::pattern_song::pattern_sequencer_focus(&key))
            }
            Some((view, id)) if view == crate::extension::EVENT_LIST => {
                Some(crate::gui::clip_panes::event_list_keys::focus_id(view, id))
            }
            Some((view, id))
                if view == crate::extension::SONG || view == crate::extension::PATTERN_LIST =>
            {
                Some(crate::gui::pattern_song::keys::focus_id(view, id))
            }
            _ => None,
        });
        ui.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
            if let Some(widget) = widget {
                memory.request_focus(widget);
            }
        });
    }

    pub(super) fn toggle_fold(&mut self, ui: &egui::Ui, tile: TileId, focus: &mut Option<TileId>) {
        let Some(group) = self.collapse.group(tile) else {
            return;
        };
        if !self.folded_tabs.remove(&group.members) {
            self.folded_tabs.insert(group.members.clone());
            self.collapse.folded.insert(tile);
            if *focus == Some(tile) {
                *focus = self.step_focus(*focus, false);
                self.apply_widget_focus(ui, *focus);
                if focus.is_none() && ui.ctx().viewport_id() != egui::ViewportId::ROOT {
                    ui.ctx()
                        .send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
                }
            }
        } else {
            self.collapse.folded.remove(&tile);
        }
        ui.ctx().request_repaint();
    }

    /// Whether the keys of the panes of `host` act: nothing covers them and their window
    /// has the OS focus.
    pub(super) fn takes_shortcuts(&self, ui: &egui::Ui, host: egui::Id) -> bool {
        let finder = self.editor.pane_collapse.finder.as_ref();
        !self.preparing
            && ui.is_enabled()
            && !self.editor.script_editor.snippets_open()
            && finder.is_none_or(|finder| finder.host != host)
            && ui.input(|input| input.focused)
            && ui.memory(|memory| memory.top_modal_layer().is_none())
    }

    pub(super) fn fold_shortcuts(
        &mut self,
        ui: &egui::Ui,
        host: egui::Id,
        focus: &mut Option<TileId>,
    ) {
        let command = ui.input_mut(|input| {
            [
                Command::FoldPane,
                Command::FocusNextPane,
                Command::FocusPreviousPane,
                Command::FindPaneFold,
            ]
            .into_iter()
            .find(|&command| consume(input, command))
        });
        match command {
            Some(Command::FoldPane) => {
                if let Some(tile) = *focus {
                    self.toggle_fold(ui, tile, focus);
                }
            }
            Some(Command::FocusNextPane | Command::FocusPreviousPane) => {
                let next = self.step_focus(*focus, command == Some(Command::FocusPreviousPane));
                if next != *focus {
                    self.apply_widget_focus(ui, next);
                    *focus = next;
                }
            }
            Some(Command::FindPaneFold) => {
                self.editor.pane_collapse.finder = Some(Finder {
                    host,
                    previous_focus: ui.memory(|memory| memory.focused()),
                    query: String::new(),
                    filter: Filter::default(),
                    selected: 0,
                });
            }
            _ => {}
        }
    }

    pub(super) fn show_fold_finder(
        &mut self,
        ui: &egui::Ui,
        tree: &Tree<Pane>,
        focus: &mut Option<TileId>,
    ) {
        let state = &mut self.editor.pane_collapse;
        let Some(mut finder) = state.finder.take_if(|finder| finder.host == tree.id()) else {
            return;
        };
        if !ui.is_enabled() || self.preparing || self.collapse.groups.len() < 2 {
            return;
        }
        let entries: Vec<_> = self
            .collapse
            .groups
            .iter()
            .filter_map(|group| {
                let pane = tree.tiles.get_pane(&group.active)?;
                let title = pane.title(&self.windows, &self.labels);
                Some((
                    group.tile,
                    &group.key,
                    render("pane_fold_entry", &[("pane", title)]),
                ))
            })
            .collect();
        match finder.show(ui.ctx(), &entries, &state.finder_history) {
            FinderAction::Wait => self.editor.pane_collapse.finder = Some(finder),
            action => {
                if let Some(id) = finder.previous_focus {
                    ui.memory_mut(|memory| memory.request_focus(id));
                }
                if let FinderAction::Toggle(tile) = action {
                    if let Some(group) = self.collapse.group(tile) {
                        state.finder_history.record(&finder.query, &group.key);
                    }
                    self.toggle_fold(ui, tile, focus);
                }
            }
        }
    }
}

enum FinderAction {
    Wait,
    Close,
    Toggle(TileId),
}

impl Finder {
    fn show(
        &mut self,
        ctx: &egui::Context,
        entries: &[(TileId, &Pane, String)],
        history: &History,
    ) -> FinderAction {
        let id = self.host.with("pane-fold-finder");
        let response = egui::Modal::new(id).show(ctx, |ui| {
            let (up, down, confirm) = ui.input_mut(|input| {
                let mods = egui::Modifiers::NONE;
                if input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Ime(_)))
                {
                    return (false, false, false);
                }
                (
                    input.consume_key(mods, egui::Key::ArrowUp),
                    input.consume_key(mods, egui::Key::ArrowDown),
                    input.consume_key(mods, egui::Key::Enter),
                )
            });
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text(t("pane_find_fold"))
                    .desired_width(300.0),
            );
            field.request_focus();
            if self.filter.update_literal(&self.query) {
                self.selected = 0;
            }
            let mut rows: Vec<_> = entries
                .iter()
                .filter(|(_, _, word)| self.filter.matches_fields(&[word]))
                .collect();
            rows.sort_by_cached_key(|(_, pane, _)| history.rank(&self.query, pane));
            self.selected = self.selected.saturating_sub(usize::from(up));
            self.selected = (self.selected + usize::from(down)).min(rows.len().saturating_sub(1));
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .show(ui, |ui| {
                    for (index, (tile, _, word)) in rows.iter().enumerate() {
                        let selected = index == self.selected;
                        let row = ui.selectable_label(selected, word);
                        if selected && (up || down || field.changed()) {
                            row.scroll_to_me(None);
                        }
                        if row.clicked() || (selected && confirm) {
                            return Some(*tile);
                        }
                    }
                    None
                })
                .inner
        });
        if let Some(tile) = response.inner {
            FinderAction::Toggle(tile)
        } else if response.should_close() {
            FinderAction::Close
        } else {
            FinderAction::Wait
        }
    }
}
