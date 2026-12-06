//! The VOICEVOX singer pane: the DLL's pane gets the caret's script cell and may hand back
//! that cell rewritten to name another singer; the app puts it in place and runs it again,
//! so the phrase is sung in the new voice. The rest of the app calls in only through thin
//! entries (ADR 0067).
use super::Editor;
use crate::execution::{Request, Scope};
use eframe::egui;
use repl_extension_api::{
    voicevox::{Edit, VoicePane},
    Frame,
};
use std::cell::Cell;

#[cfg(test)]
mod cell_names_tests;
#[cfg(test)]
mod draw_tests;
pub(crate) mod voicevox_regression;

impl Editor {
    pub(super) fn voicevox_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        frame: Frame,
    ) {
        let caret = self.script_editor.caret();
        let cell = crate::execution::request(&self.code, caret, caret, Scope::Cell);
        let edit = Cell::new(None);
        let voicevox = VoicePane {
            cell: &cell.code,
            caret: caret.saturating_sub(cell.chars.start),
            edit: &edit,
        };
        let frame = Frame {
            voicevox: Some(voicevox),
            ..frame
        };
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        let Some(edit) = edit.take() else {
            return;
        };
        let (code, caret) = splice(&self.code, &cell, caret, edit);
        self.script_editor
            .replace_code(ui.ctx(), &mut self.code, code, caret);
        let ready = self
            .control
            .as_ref()
            .is_some_and(|control| control.ready && !control.stopping)
            && !self.startup.is_preparing()
            && !self.snippet_execution.is_pending();
        if ready {
            let request = crate::execution::request(&self.code, caret, caret, Scope::Cell);
            self.run(ui.ctx(), request);
        }
    }
}

/// `code` with `cell` replaced by the edit, and the caret: the edit's, or `caret` as it was
/// when it is before the cell (on the cell's marker line).
pub(super) fn splice(code: &str, cell: &Request, caret: usize, edit: Edit) -> (String, usize) {
    let byte = |chars: usize| {
        code.char_indices()
            .nth(chars)
            .map_or(code.len(), |(at, _)| at)
    };
    let (start, end) = (byte(cell.chars.start), byte(cell.chars.end));
    let spliced = format!("{}{}{}", &code[..start], edit.cell, &code[end..]);
    let caret = if caret < cell.chars.start {
        caret
    } else {
        cell.chars.start + edit.caret
    };
    (spliced, caret)
}
