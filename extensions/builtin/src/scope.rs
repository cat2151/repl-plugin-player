use eframe::egui;
use repl_extension_api::Frame;

#[path = "../../../src/scope_waveform.rs"]
mod waveform;

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let waveform = crate::audio_input::select(ui, frame).and_then(|audio| audio.waveform.as_ref());
    let (samples, shift) = waveform.map_or((&[][..], 0.0), |waveform| {
        (waveform.samples, waveform.shift_samples)
    });
    waveform::show(ui, samples, shift);
}
