//! The VOICEVOX singers, with the caret cell's singer shown chosen; a click names another.
use eframe::egui;
use repl_extension_api::{
    voicevox::{Voice, Voices},
    Frame,
};
use std::time::Duration;

/// How strongly the singers the mascot has a look of are tinted, against the selection.
const WITH_LOOK_TINT: f32 = 0.2;

pub(super) fn show(ui: &mut egui::Ui, frame: &Frame) {
    let Some(pane) = &frame.voicevox else {
        ui.spinner();
        return;
    };
    let voices = match pane.voices {
        Voices::Loading => {
            ui.spinner();
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return;
        }
        Voices::Failed(error) => {
            ui.colored_label(ui.visuals().error_fg_color, error);
            // The app fetches again only while the pane is drawn.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            return;
        }
        Voices::Ready(voices) => voices,
    };
    // The styles listed are those of the character the cell names, else of the first one.
    let named = voices
        .iter()
        .find(|voice| Some(voice.name.as_str()) == pane.character);
    let listed = named.or(voices.first());
    let same_character = |a: &Voice, b: &Voice| a.speaker_uuid == b.speaker_uuid;
    ui.columns(2, |columns| {
        list(&mut columns[0], "voicevox_characters", |ui| {
            // A character's first style comes first in the list, and is the one a click names.
            let mut characters: Vec<&Voice> = Vec::new();
            for voice in voices {
                if !characters.iter().any(|seen| same_character(seen, voice)) {
                    characters.push(voice);
                }
            }
            let (with_look, without): (Vec<_>, Vec<_>) = characters
                .into_iter()
                .partition(|voice| pane.with_look.contains(&voice.name.as_str()));
            let row = |ui: &mut egui::Ui, voice: &Voice| {
                let current = named.is_some_and(|named| same_character(named, voice));
                if ui.selectable_label(current, &voice.name).clicked() && !current {
                    pane.clicked.set(Some(voice.style_id));
                }
            };
            if !with_look.is_empty() {
                egui::Frame::new()
                    .fill(
                        ui.visuals()
                            .selection
                            .bg_fill
                            .gamma_multiply(WITH_LOOK_TINT),
                    )
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        for voice in with_look {
                            row(ui, voice);
                        }
                    });
            }
            for voice in without {
                row(ui, voice);
            }
        });
        list(&mut columns[1], "voicevox_styles", |ui| {
            let Some(listed) = listed else {
                return;
            };
            for voice in voices.iter().filter(|voice| same_character(voice, listed)) {
                let current = named.is_some() && Some(voice.style_name.as_str()) == pane.style;
                if ui.selectable_label(current, &voice.style_name).clicked() {
                    pane.clicked.set(Some(voice.style_id));
                }
            }
        });
    });
}

fn list(ui: &mut egui::Ui, salt: &str, rows: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink(false)
        .show(ui, rows);
}
