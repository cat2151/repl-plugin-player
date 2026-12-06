//! The VOICEVOX singer pane: the engine's singers, with the singer the caret's script cell
//! names shown chosen. A click writes the clicked singer's names into that cell and runs
//! it again, so the phrase is sung in the new voice, and shows the new singer as the mascot.
//! The rest of the app calls in only through thin entries (ADR 0067).
use super::{mascot_playback::has_look, Editor};
use crate::execution::Scope;
use crate::voicevox::voices::{self, Catalog};
use eframe::egui;
use repl_extension_api::{
    voicevox::{VoicePane, Voices},
    Frame,
};
use std::cell::Cell;

mod cell_names;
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
        let catalog = voices::catalog();
        let caret = self.script_editor.caret();
        let names = cell_names::read(&self.code, caret);
        let clicked = Cell::new(None);
        let psd_file_names = self.mascot_playback.psd_file_names();
        let mut with_look: Vec<&str> = Vec::new();
        if let (Catalog::Ready(list), Some(psd_file_names)) = (&catalog, &psd_file_names) {
            for voice in list.iter() {
                let name = voice.name.as_str();
                if !with_look.contains(&name) && has_look(psd_file_names, name) {
                    with_look.push(name);
                }
            }
        }
        let voicevox = VoicePane {
            voices: match &catalog {
                Catalog::Loading => Voices::Loading,
                Catalog::Ready(list) => Voices::Ready(list),
                Catalog::Failed(error) => Voices::Failed(error),
            },
            character: names.character.as_ref().map(|name| name.text.as_str()),
            style: names.style.as_ref().map(|name| name.text.as_str()),
            with_look: &with_look,
            clicked: &clicked,
        };
        let frame = Frame {
            voicevox: Some(voicevox),
            ..frame
        };
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        let (Some(style_id), Catalog::Ready(list)) = (clicked.get(), &catalog) else {
            return;
        };
        let Some(voice) = list.iter().find(|voice| voice.style_id == style_id) else {
            return;
        };
        let rewritten =
            cell_names::rewrite(&self.code, caret, &names, &voice.name, &voice.style_name);
        let Some((code, caret)) = rewritten else {
            return;
        };
        self.script_editor
            .replace_code(ui.ctx(), &mut self.code, code, caret);
        if let Some(from) = &names.character {
            self.mascot_playback
                .change_character(&from.text, &voice.name);
        }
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
