//! The Track Scales pane: each track's pitch classes drawn by `builtin.dll`.
//! The rest of the app calls in only through thin entries (ADR 0067).
use super::Editor;
use crate::timeline::projection::View;
use eframe::egui;
use repl_extension_api::Frame;

#[cfg(test)]
mod draw_tests;
#[cfg(test)]
mod project_test;

impl Editor {
    pub(super) fn track_scales_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        frame: Frame<'_>,
        view: Option<&View>,
    ) {
        // A shorter-lived frame, so it can borrow the pitches.
        let mut frame = frame;
        let track_pitches =
            super::clip_panes::track_pitches(view, self.timeline_at.elapsed().as_secs_f64());
        frame.track_pitches = &track_pitches;
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
    }
}
