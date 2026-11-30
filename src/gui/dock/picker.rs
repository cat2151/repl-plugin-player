use super::{file, history, initial, owner, persist, Layout};
use crate::i18n::t;
use eframe::egui;

const ORIGINAL_ROW: usize = 0;
const INITIAL_ROW: usize = 1;

#[derive(Default)]
pub(in crate::gui) struct Picker(Option<Session>);

struct Session {
    original: Layout,
    entries: Vec<history::Entry>,
    selected: usize,
    preview_valid: bool,
    error: Option<String>,
    original_timestamp: Option<String>,
    name_edit: Option<NameEdit>,
}

struct NameEdit {
    draft: String,
    timestamp: Option<String>,
    focus: bool,
}

enum Action {
    Browse(Input),
    EditName,
    SaveName,
    CancelName,
    Close,
    None,
}

struct Input {
    selected: usize,
    confirm: bool,
    cancel: bool,
}

impl Picker {
    pub fn active(&self) -> bool {
        self.0.is_some()
    }

    pub fn open(
        &mut self,
        layout: &Layout,
        source: Option<&persist::LayoutFile>,
    ) -> Result<(), String> {
        let source = source.ok_or(t("m064"))?;
        source.check_history()?;
        let entries = history::entries(&source.history_directory())?;
        self.0 = Some(Session {
            original: layout.clone(),
            original_timestamp: matching_timestamp(&entries, layout),
            entries,
            selected: ORIGINAL_ROW,
            preview_valid: true,
            error: None,
            name_edit: None,
        });
        Ok(())
    }

    pub fn cancel(&mut self, layout: &mut Layout) {
        if let Some(session) = self
            .0
            .take()
            .filter(|session| session.selected != ORIGINAL_ROW)
        {
            *layout = restored(session.original);
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        layout: &mut Layout,
        source: &mut persist::LayoutFile,
    ) {
        let Some(session) = &mut self.0 else {
            return;
        };
        let title = t("layout_history_title");
        let viewport = egui::ViewportId::from_hash_of("layout_history");
        let builder = egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([350.0, 360.0]);
        let action = ctx.show_viewport_immediate(viewport, builder, |ui, class| {
            if class == egui::ViewportClass::EmbeddedWindow {
                egui::Modal::new(viewport.0)
                    .show(ui.ctx(), |ui| session.list(ui))
                    .inner
            } else {
                egui::CentralPanel::default()
                    .show(ui, |ui| session.list(ui))
                    .inner
            }
        });
        owner::own(super::super::TITLE, &[title.to_owned()]);
        match action {
            Action::Browse(input) => self.apply_input(input, layout, source),
            Action::Close => self.cancel(layout),
            Action::EditName => {
                let session = self.0.as_mut().unwrap();
                session.name_edit = Some(NameEdit {
                    draft: session.selected_name().unwrap_or_default().to_owned(),
                    timestamp: session
                        .selected_entry()
                        .map(|entry| entry.timestamp.clone()),
                    focus: true,
                });
                session.error = None;
            }
            Action::SaveName => self.0.as_mut().unwrap().save_name(layout, source),
            Action::CancelName => {
                let session = self.0.as_mut().unwrap();
                session.name_edit = None;
                session.error = None;
            }
            Action::None => {}
        }
    }

    fn apply_input(&mut self, input: Input, layout: &mut Layout, source: &mut persist::LayoutFile) {
        if input.cancel {
            self.cancel(layout);
            return;
        }
        let Some(session) = &mut self.0 else {
            return;
        };
        if input.selected != session.selected {
            session.preview(input.selected, layout);
        }
        if input.confirm {
            if session.selected == ORIGINAL_ROW {
                self.0 = None;
            } else if session.preview_valid {
                match source.confirm(&session.original, layout) {
                    Ok(()) => self.0 = None,
                    Err(error) => session.error = Some(error),
                }
            }
        }
    }
}

impl Session {
    fn list(&mut self, ui: &mut egui::Ui) -> Action {
        if ui.input(|input| input.viewport().close_requested()) {
            return Action::Close;
        }
        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, &*crate::screen_text::mask(error));
        }
        if let Some(edit) = &mut self.name_edit {
            let action = edit.show(ui);
            let mut selected = self.selected;
            ui.add_enabled_ui(false, |ui| self.rows(ui, &mut selected));
            return action;
        }
        let can_edit = self.selected == ORIGINAL_ROW
            || (self.selected > INITIAL_ROW
                && self.entries[self.selected - INITIAL_ROW - 1]
                    .snapshot
                    .is_ok());
        let edit = ui.add_enabled(can_edit, egui::Button::new(t("layout_history_edit_name")));
        if can_edit
            && (edit.clicked()
                || ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F2)))
        {
            return Action::EditName;
        }
        let mut input = ui.input_mut(|input| {
            let key = egui::Modifiers::NONE;
            let mut selected = self.selected;
            if input.consume_key(key, egui::Key::ArrowUp) {
                selected = selected.saturating_sub(1);
            }
            if input.consume_key(key, egui::Key::ArrowDown) {
                selected = (selected + 1).min(INITIAL_ROW + self.entries.len());
            }
            Input {
                selected,
                confirm: input.consume_key(key, egui::Key::Enter),
                cancel: input.consume_key(key, egui::Key::Escape),
            }
        });
        self.rows(ui, &mut input.selected);
        Action::Browse(input)
    }

    fn original_entry(&self) -> Option<&history::Entry> {
        let timestamp = self.original_timestamp.as_deref()?;
        self.entries
            .iter()
            .find(|entry| entry.timestamp == timestamp)
    }

    fn original_name(&self) -> Option<&str> {
        self.original_entry()?.name()
    }

    fn selected_name(&self) -> Option<&str> {
        self.selected_entry()?.name()
    }

    fn selected_entry(&self) -> Option<&history::Entry> {
        if self.selected == ORIGINAL_ROW {
            self.original_entry()
        } else {
            self.entries
                .get(self.selected.checked_sub(INITIAL_ROW + 1)?)
        }
    }

    fn save_name(&mut self, layout: &mut Layout, source: &persist::LayoutFile) {
        let Some(edit) = &self.name_edit else { return };
        let name = edit.draft.trim();
        if name == self.selected_name().unwrap_or_default() {
            self.name_edit = None;
            return;
        }
        let directory = source.history_directory();
        let current = self
            .selected
            .checked_sub(INITIAL_ROW + 1)
            .map(|index| &self.entries[index]);
        let result = match current {
            Some(entry) => history::rename(&directory, entry, name),
            None => history::name_layout(&directory, &self.original, name),
        }
        .and_then(|()| history::entries(&directory));
        match result {
            Ok(entries) => {
                let selected = current.and_then(|entry| {
                    entries
                        .iter()
                        .position(|updated| updated.timestamp == entry.timestamp)
                });
                self.original_timestamp = matching_timestamp(&entries, &self.original);
                self.entries = entries;
                if self.selected != ORIGINAL_ROW {
                    if let Some(index) = selected {
                        self.selected = index + INITIAL_ROW + 1;
                    } else {
                        self.preview(ORIGINAL_ROW, layout);
                    }
                }
                self.name_edit = None;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn rows(&self, ui: &mut egui::Ui, selected_row: &mut usize) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let labels = [
                (self.original_name(), t("layout_history_original")),
                (None, t("layout_history_initial")),
            ]
            .into_iter()
            .chain(
                self.entries
                    .iter()
                    .map(|entry| (entry.name(), entry.timestamp.as_str())),
            );
            for (index, (name, fallback)) in labels.enumerate() {
                let selected = *selected_row == index;
                let label = match name {
                    Some(name) if index == ORIGINAL_ROW => {
                        format!("{}  ·  {fallback}", crate::screen_text::mask(name)).into()
                    }
                    Some(name) => crate::screen_text::mask(name),
                    None => fallback.into(),
                };
                let response = ui.selectable_label(selected, label.as_ref());
                if selected && self.selected != index {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    *selected_row = index;
                }
            }
        });
    }

    fn preview(&mut self, index: usize, layout: &mut Layout) {
        self.selected = index;
        if index == ORIGINAL_ROW {
            *layout = restored(self.original.clone());
            self.preview_valid = true;
            self.error = None;
            return;
        }
        let extensions = &self.original.extensions;
        let read = if index == INITIAL_ROW {
            Ok(initial(extensions))
        } else {
            let entry = &self.entries[index - INITIAL_ROW - 1];
            entry
                .snapshot
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|snapshot| file::read_snapshot(snapshot.layout.clone(), extensions))
                .and_then(persist::resolve)
                .map_err(|error| format!("{}: {error}", entry.timestamp))
        };
        self.preview_valid = read.is_ok();
        match read {
            Ok(mut target) => {
                target.main.position = target
                    .main
                    .position
                    .or(current_main(&self.original).position);
                *layout = self.original.clone();
                persist::apply(layout, target);
                for float in &layout.floating {
                    if float.panes().iter().all(super::Pane::is_script) {
                        let id = float.id;
                        if let Some(&rect) = self
                            .original
                            .seen
                            .get(&id)
                            .or(self.original.placed.get(&id))
                        {
                            layout.placed.insert(id, rect);
                        }
                    }
                }
                layout.switched = true;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }
}

impl NameEdit {
    fn show(&mut self, ui: &mut egui::Ui) -> Action {
        if let Some(timestamp) = &self.timestamp {
            ui.small(timestamp);
        }
        let field =
            ui.add(egui::TextEdit::singleline(&mut self.draft).hint_text(t("layout_history_name")));
        if std::mem::take(&mut self.focus) {
            field.request_focus();
        }
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let escaped =
            ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        ui.horizontal(|ui| {
            let pressed_save = ui.button(t("settings_save")).clicked();
            let pressed_cancel = ui.button(t("layout_history_cancel_name")).clicked();
            if escaped || pressed_cancel {
                Action::CancelName
            } else if entered || pressed_save {
                Action::SaveName
            } else {
                Action::None
            }
        })
        .inner
    }
}

fn matching_timestamp(entries: &[history::Entry], original: &Layout) -> Option<String> {
    history::original_entry(entries, original).map(|entry| entry.timestamp.clone())
}

fn restored(mut layout: Layout) -> Layout {
    layout
        .placed
        .extend(layout.seen.iter().map(|(&id, &rect)| (id, rect)));
    layout.main = current_main(&layout);
    layout.fresh.clear();
    layout.switched = true;
    layout
}

fn current_main(layout: &Layout) -> crate::config::Window {
    let mut main = layout.main;
    if let Some(rect) = layout.seen.get(&egui::ViewportId::ROOT) {
        main.position = Some([rect.min.x, rect.min.y]);
        main.size = [rect.width(), rect.height()];
    }
    main
}

#[cfg(test)]
#[path = "picker_tests.rs"]
mod tests;
