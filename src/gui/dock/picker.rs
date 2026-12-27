use super::{Layout, file, history, initial, owner, persist};
use crate::i18n::t;
use eframe::egui;

const ORIGINAL_ROW: usize = 0;
const INITIAL_ROW: usize = 1;

pub(in crate::gui) mod preset;
mod view;

#[derive(Default)]
pub(in crate::gui) struct Picker(Option<Session>);

pub(in crate::gui) enum InputChange {
    Keep,
    Preview,
    Restore,
}

struct Session {
    original: Layout,
    /// The list shows these instead of the history; `entries` is then empty.
    presets: Option<Vec<preset::Preset>>,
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
    TogglePin(usize),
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

    /// The extensions on when the list opened; `None` while it is closed.
    pub fn original_extensions(&self) -> Option<&[String]> {
        Some(&self.0.as_ref()?.original.extensions)
    }

    /// Lists `presets`, or the history without them.
    pub fn open(
        &mut self,
        layout: &Layout,
        source: Option<&persist::LayoutFile>,
        presets: Option<Vec<preset::Preset>>,
    ) -> Result<(), String> {
        let source = source.ok_or(t("m064"))?;
        source.check_history()?;
        let mut session = Session {
            original: layout.clone(),
            original_timestamp: None,
            presets,
            entries: Vec::new(),
            selected: ORIGINAL_ROW,
            preview_valid: true,
            error: None,
            name_edit: None,
        };
        if session.presets.is_none() {
            session.set_entries(history::entries(&source.history_directory())?);
        }
        self.0 = Some(session);
        Ok(())
    }

    pub fn cancel(&mut self, layout: &mut Layout) {
        if let Some(session) = self
            .0
            .take()
            .filter(|session| session.selected != ORIGINAL_ROW)
        {
            switch(layout, restored(session.original));
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        layout: &mut Layout,
        source: &mut persist::LayoutFile,
    ) -> InputChange {
        let Some(session) = &mut self.0 else {
            return InputChange::Keep;
        };
        let key = if session.presets.is_some() {
            "layout_preset_title"
        } else {
            "layout_history_title"
        };
        let title = t(key);
        let viewport = egui::ViewportId::from_hash_of(key);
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
            Action::Browse(input) => return self.apply_input(input, layout, source),
            Action::TogglePin(index) => return session.toggle_pin(index, layout, source),
            Action::Close => {
                self.cancel(layout);
                return InputChange::Restore;
            }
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
            Action::SaveName => {
                let session = self.0.as_mut().unwrap();
                let before = session.selected;
                session.save_name(layout, source);
                if before != ORIGINAL_ROW && session.selected == ORIGINAL_ROW {
                    return InputChange::Restore;
                }
            }
            Action::CancelName => {
                let session = self.0.as_mut().unwrap();
                session.name_edit = None;
                session.error = None;
            }
            Action::None => {}
        }
        InputChange::Keep
    }

    fn apply_input(
        &mut self,
        input: Input,
        layout: &mut Layout,
        source: &mut persist::LayoutFile,
    ) -> InputChange {
        if input.cancel {
            self.cancel(layout);
            return InputChange::Restore;
        }
        let Some(session) = &mut self.0 else {
            return InputChange::Keep;
        };
        let mut change = InputChange::Keep;
        if input.selected != session.selected {
            session.preview(input.selected, layout);
            if session.preview_valid {
                change = if session.selected == ORIGINAL_ROW {
                    InputChange::Restore
                } else {
                    InputChange::Preview
                };
            }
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
        change
    }
}

impl Session {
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
        .and_then(|()| self.reload_entries(layout, source));
        match result {
            Ok(_) => {
                self.name_edit = None;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn toggle_pin(
        &mut self,
        index: usize,
        layout: &mut Layout,
        source: &persist::LayoutFile,
    ) -> InputChange {
        let entry = &self.entries[index];
        let result = history::set_pinned(&source.history_directory(), entry, !entry.pinned())
            .and_then(|()| self.reload_entries(layout, source));
        match result {
            Ok(change) => {
                if self.preview_valid {
                    self.error = None;
                }
                change
            }
            Err(error) => {
                self.error = Some(error);
                InputChange::Keep
            }
        }
    }

    fn reload_entries(
        &mut self,
        layout: &mut Layout,
        source: &persist::LayoutFile,
    ) -> Result<InputChange, String> {
        let entries = history::entries(&source.history_directory())?;
        let selected = self
            .selected
            .checked_sub(INITIAL_ROW + 1)
            .map(|index| self.entries[index].timestamp.clone());
        self.set_entries(entries);
        let Some(timestamp) = selected else {
            return Ok(InputChange::Keep);
        };
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.timestamp == timestamp)
        {
            self.selected = index + INITIAL_ROW + 1;
            Ok(InputChange::Keep)
        } else {
            self.preview(ORIGINAL_ROW, layout);
            Ok(InputChange::Restore)
        }
    }

    /// History is newest first on disk. Keep that order within each pin group.
    fn set_entries(&mut self, mut entries: Vec<history::Entry>) {
        self.original_timestamp =
            history::original_entry(&entries, &self.original).map(|entry| entry.timestamp.clone());
        entries.sort_by_key(|entry| !entry.pinned());
        self.entries = entries;
    }

    fn preview(&mut self, index: usize, layout: &mut Layout) {
        self.selected = index;
        if index == ORIGINAL_ROW {
            switch(layout, restored(self.original.clone()));
            self.preview_valid = true;
            self.error = None;
            return;
        }
        let extensions = &self.original.extensions;
        let read = if let Some(presets) = &self.presets {
            presets[index - ORIGINAL_ROW - 1].read(extensions)
        } else if index == INITIAL_ROW {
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
                let mut inputs = target.inputs.take().unwrap_or_else(|| {
                    if self.presets.is_none() && index == INITIAL_ROW {
                        Default::default()
                    } else {
                        self.original.inputs.clone().unwrap_or_default()
                    }
                });
                super::pane_inputs::retain_layout_panes(&mut inputs, &target);
                target.inputs = Some(inputs);
                target.surfaces = self.original.surfaces.clone();
                if target.main.position.is_none() {
                    let main = current_main(&self.original);
                    target.main.position = main.position;
                    if self.presets.is_some() {
                        target.main.size = main.size;
                    }
                }
                let mut next = self.original.clone();
                persist::apply(&mut next, target);
                for float in &next.floating {
                    if float.panes().iter().all(super::Pane::is_transient) {
                        let id = float.id;
                        if let Some(&rect) = self
                            .original
                            .seen
                            .get(&id)
                            .or(self.original.placed.get(&id))
                        {
                            next.placed.insert(id, rect);
                        }
                    }
                }
                switch(layout, next);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }
}

fn restored(mut layout: Layout) -> Layout {
    layout
        .placed
        .extend(layout.seen.iter().map(|(&id, &rect)| (id, rect)));
    layout.main = current_main(&layout);
    layout.fresh.clear();
    layout
}

/// Shows `next`, leaving the main window alone when it is already there.
fn switch(layout: &mut Layout, mut next: Layout) {
    next.switched = true;
    next.keep_main = next.main == current_main(layout);
    *layout = next;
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
