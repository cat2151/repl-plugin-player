//! Extensions turned on while the app runs, by `repl.ui.enableExtension` or a
//! settings checkbox.
use super::Editor;

impl Editor {
    /// Turns on in this run what a script or a checkbox turned on; a checkbox's pane is
    /// shown as well.
    pub(super) fn apply_extension_enables(&mut self) {
        for view in crate::script_ui::take_extension_enables() {
            if let Err(error) = self.settings.enable_extension(&view) {
                self.error(crate::i18n::t("stage_script"), error);
            }
            self.layout.enable_extension(&view);
        }
        for view in self.settings.take_turned_on() {
            self.layout.enable_extension(&view);
            self.layout.show_pane(&view);
        }
        crate::script_ui::set_enabled_extensions(&self.layout.extensions);
    }
}
