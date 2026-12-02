use eframe::egui;
use repl_extension_api::{audio::Waveform, Frame};

#[path = "../../../src/scope_waveform.rs"]
mod waveform;

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let waveform = crate::audio_input::select(ui, frame).and_then(|audio| audio.waveform.as_ref());
    plot(ui, waveform, egui::vec2(ui.available_width(), 100.0));
}

pub(crate) fn plot(ui: &mut egui::Ui, waveform: Option<&Waveform>, size: egui::Vec2) {
    let (samples, shift) = waveform.map_or((&[][..], 0.0), |waveform| {
        (waveform.samples, waveform.shift_samples)
    });
    waveform::plot(ui, samples, shift, size);
}
