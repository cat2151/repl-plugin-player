//! What the app gives the Track Overview pane beyond the timeline, the names of the Pattern
//! Song's clips, and what a click on the pane does. `builtin.dll` draws the pane from
//! [`super::tracks`].
#[cfg(test)]
mod draw_tests;
#[cfg(test)]
mod navigation_tests;
#[cfg(test)]
mod pane;
#[cfg(test)]
mod playback_tests;
pub(crate) mod track_overview_regression;
#[cfg(test)]
mod tracks_tests;

use super::Editor;
use eframe::egui;
use pattern_song::State;
use repl_extension_api::{clips::Request, tracks::Click};
use std::collections::HashMap;
use timeline_view::projection::View;

/// The name of the pattern each clip the Song, a Scene or the Pattern list wrote sounds, by
/// the clip's id.
pub(super) fn clip_names(state: &State) -> HashMap<&str, &str> {
    let song = state.song.iter().flat_map(|song| &song.clips);
    let placed = song.map(|clip| (clip.id.as_str(), clip.pattern));
    let auditioned = (state.audition.iter()).map(|a| (a.clip_id.as_str(), a.pattern));
    placed
        .chain(auditioned)
        .filter_map(|(id, pattern)| Some((id, state.collection.pattern(pattern)?.name.as_str())))
        .collect()
}

impl Editor {
    /// What a click on a pane of the tracks does; the one place that gives a click its
    /// meaning. A measure plays from its start; the minimap moves playback there while it
    /// plays.
    pub(super) fn track_click(&mut self, ctx: &egui::Context, view: &View, click: Click) {
        let beat = match click {
            Click::Measure { beat, .. } => beat,
            Click::Minimap { beat } if view.playing => beat,
            Click::Minimap { .. } => return,
        };
        let stage = crate::i18n::t("pane_track_overview");
        self.transport(ctx, view, Request::Play { beat, end: None }, stage);
    }
}
