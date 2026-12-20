//! The light of a region that just sounded.
use eframe::egui::{self, Color32, Rect};
use std::time::{Duration, Instant};

/// Two sixteenths at 128 BPM: a repeated note still dims between its onsets.
const FADE: Duration = Duration::from_millis(234);
const PEAK: f32 = 0.6;

/// Lights `rect` less the longer ago the pulse was. Returns whether it is lit. Every OS window
/// has its own egui clock, so a pane that moves to another one needs a time they share.
pub(super) fn draw(ui: &egui::Ui, rect: Rect, pulsed: Option<Instant>) -> bool {
    let age = pulsed.map(|at| at.elapsed());
    let Some(age) = age.filter(|age| *age < FADE) else {
        return false;
    };
    let left = 1.0 - age.as_secs_f32() / FADE.as_secs_f32();
    let alpha = (PEAK * left * left * 255.0).round() as u8;
    ui.painter()
        .rect_filled(rect, 0, Color32::from_white_alpha(alpha));
    ui.ctx().request_repaint_after(Duration::from_millis(16));
    true
}

#[cfg(test)]
mod tests;
