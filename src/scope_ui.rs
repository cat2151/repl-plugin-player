use crate::{scope, scope_waveform};
use eframe::egui;

pub fn show(ui: &mut egui::Ui, scope: Option<&scope::Scope>) {
    let frame = scope.and_then(scope::Scope::display);
    let (samples, shift) = frame.as_ref().map_or((&[][..], 0.0), |frame| {
        (frame.samples.as_slice(), frame.shift_samples)
    });
    scope_waveform::plot(ui, samples, shift, egui::vec2(ui.available_width(), 100.0));
}
