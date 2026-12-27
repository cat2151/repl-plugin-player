//! The keys taken at the start of each pass, before any pane is drawn, so that the focus
//! of a pane or a hidden editor tab never holds them back.
use super::Editor;
use eframe::egui;

impl Editor {
    /// `focus_editor` and the `[global]` table of `keybinds.toml` other than the pane keys,
    /// which each dock window takes for itself. The Snippets window lives in the editor
    /// pane, so its key also brings the editor's tab to the front.
    pub(super) fn take_global_keys(&mut self, ctx: &egui::Context) {
        let to_editor = self.script_editor.tab_to_editor(ctx);
        let snippets = self.script_editor.take_snippets_shortcut(ctx);
        if to_editor || snippets {
            self.pane_collapse.reveal_editor();
        }
        self.settings.shortcut(ctx);
        use super::help::Focus;
        let focus = if self.script_editor.snippets_open() {
            Focus::Snippets
        } else if super::clip_panes::event_list_keys::focused(ctx) {
            Focus::EventList
        } else if super::clip_panes::step_sequencer_focused(ctx) {
            Focus::StepSequencer
        } else if super::pattern_song::pattern_sequencer_focused(ctx) {
            Focus::PatternSequencer
        } else {
            Focus::Editor
        };
        self.help.shortcut(ctx, focus);
    }
}
