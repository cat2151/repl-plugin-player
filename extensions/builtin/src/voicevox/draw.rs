//! The singers listed, with the cell's singer shown chosen.
use eframe::egui;
use std::time::Duration;
use voicevox_voices::Voice;

/// How strongly the singers the mascot has a look of are tinted, against the selection.
const WITH_LOOK_TINT: f32 = 0.2;

/// The engine's singers as far as they are fetched.
pub(super) enum Voices<'a> {
    Loading,
    Ready(&'a [Voice]),
    /// Why the last fetch failed.
    Failed(&'a str),
}

/// The names the cell gives, and the singers the mascot has a look of; the others are
/// shown as the fallback look.
pub(super) struct Named<'a> {
    pub character: Option<&'a str>,
    pub style: Option<&'a str>,
    pub with_look: &'a [&'a str],
}

/// Draws the singers; the style id clicked.
pub(super) fn draw(ui: &mut egui::Ui, voices: Voices, named: &Named) -> Option<u32> {
    let voices = match voices {
        Voices::Loading => {
            ui.spinner();
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return None;
        }
        Voices::Failed(error) => {
            ui.colored_label(ui.visuals().error_fg_color, error);
            // The list is fetched again only while the pane is drawn.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            return None;
        }
        Voices::Ready(voices) => voices,
    };
    let mut clicked = None;
    // The styles listed are those of the character the cell names, else of the first one.
    let chosen = voices
        .iter()
        .find(|voice| Some(voice.name.as_str()) == named.character);
    let listed = chosen.or(voices.first());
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
                .partition(|voice| named.with_look.contains(&voice.name.as_str()));
            let mut row = |ui: &mut egui::Ui, voice: &Voice| {
                let current = chosen.is_some_and(|chosen| same_character(chosen, voice));
                if ui.selectable_label(current, &voice.name).clicked() && !current {
                    clicked = Some(voice.style_id);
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
                let current = chosen.is_some() && Some(voice.style_name.as_str()) == named.style;
                if ui.selectable_label(current, &voice.style_name).clicked() {
                    clicked = Some(voice.style_id);
                }
            }
        });
    });
    clicked
}

fn list(ui: &mut egui::Ui, salt: &str, rows: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink(false)
        .show(ui, rows);
}
