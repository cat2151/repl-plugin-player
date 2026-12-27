//! The lists a layout is chosen from, the history and the presets: opened by a script,
//! and the pane inputs and extensions that go with the layout on screen.
use super::{
    Editor,
    dock::picker::{InputChange, preset},
};
use crate::{
    i18n::t,
    script_ui::{self, layout::List},
};
use eframe::egui;

impl Editor {
    pub(super) fn open_requested_layout_list(&mut self) {
        let Some(list) = script_ui::take_layout_list_request() else {
            return;
        };
        if self.layout_picker.active() {
            return;
        }
        let (title, result) = match list {
            List::History => (t("layout_history_title"), self.open_layout_preview()),
            List::Presets => (t("layout_preset_title"), self.open_layout_presets()),
        };
        if let Err(error) = result {
            self.layout_list_error(title, error);
        }
    }

    /// The dialog is for a layout without the Execution pane, which shows the error.
    fn layout_list_error(&mut self, title: &str, error: String) {
        self.error(title, error.clone());
        script_ui::queue_dialog(script_ui::Dialog {
            title: title.into(),
            text: error,
        });
    }

    pub(super) fn open_layout_preview(&mut self) -> Result<(), String> {
        self.open_layout_picker(None)
    }

    fn open_layout_presets(&mut self) -> Result<(), String> {
        self.open_layout_picker(Some(preset::load()?))
    }

    pub(super) fn open_layout_picker(
        &mut self,
        presets: Option<Vec<preset::Preset>>,
    ) -> Result<(), String> {
        self.follow_input_places();
        if self.uses_auto_layout() {
            self.layout.inputs = Some(self.input_places(&self.layout));
        }
        self.layout_picker
            .open(&self.layout, self.layout_file.as_ref(), presets)?;
        self.preview_inputs = Some(self.input_selections());
        Ok(())
    }

    pub(super) fn cancel_layout_preview(&mut self) {
        self.layout_picker.cancel(&mut self.layout);
        if let Some(original) = self.preview_inputs.take() {
            self.restore_input_selections(original);
        }
    }

    pub(super) fn show_layout_preview(&mut self, ctx: &egui::Context) {
        let Some(enabled) = self.layout_picker.original_extensions().map(<[_]>::to_vec) else {
            return;
        };
        let Some(file) = &mut self.layout_file else {
            return;
        };
        match self.layout_picker.show(ctx, &mut self.layout, file) {
            InputChange::Keep => {}
            InputChange::Preview => self.load_layout_inputs(),
            InputChange::Restore => {
                if let Some(original) = self.preview_inputs.clone() {
                    self.restore_input_selections(original);
                }
            }
        }
        if !self.layout_picker.active() {
            self.preview_inputs = None;
            self.enable_chosen_extensions(&enabled);
        }
    }

    /// Saves the extensions the closed list left in the layout beside those `enabled`
    /// before it; a cancelled list leaves none.
    fn enable_chosen_extensions(&mut self, enabled: &[String]) {
        let mut failed = None;
        for view in &self.layout.extensions {
            if !enabled.contains(view) {
                failed = self.settings.enable_extension(view).err().or(failed);
            }
        }
        if let Some(error) = failed {
            self.layout_list_error(t("layout_preset_title"), error);
        }
    }
}
