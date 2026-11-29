use eframe::egui;
use repl_extension_api::{audio::AudioPane, Frame};

/// Draws the input selector. Returns the pane's audio when the selection did not change
/// this frame, so its samples belong to the selected input.
pub fn select<'a>(ui: &mut egui::Ui, frame: &'a Frame) -> Option<&'a AudioPane<'a>> {
    let audio = frame.audio.as_ref()?;
    let mut selected = audio.selected.get();
    let none = if frame.language == "ja" {
        "入力を選択"
    } else {
        "Select input"
    };
    let label = selected.map_or(none, |index| audio.sources[index].label.as_str());
    egui::ComboBox::from_id_salt("scope-input")
        .selected_text(label)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut selected, None, "—");
            for (index, source) in audio.sources.iter().enumerate() {
                ui.selectable_value(&mut selected, Some(index), &source.label);
            }
        });
    (selected == audio.selected.replace(selected)).then_some(audio)
}
