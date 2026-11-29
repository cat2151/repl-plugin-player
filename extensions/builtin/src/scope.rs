use eframe::egui;
use repl_extension_api::Frame;

#[path = "../../../src/scope_waveform.rs"]
mod waveform;

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let mut waveform = None;
    if let Some(audio) = &frame.audio {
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
        if selected == audio.selected.replace(selected) {
            waveform = audio.waveform.as_ref();
        }
    }
    let (samples, shift) = waveform.map_or((&[][..], 0.0), |waveform| {
        (waveform.samples, waveform.shift_samples)
    });
    waveform::show(ui, samples, shift);
}
