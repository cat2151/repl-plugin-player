//! The project's tracks for the extensions that read the whole project: the panes drawn
//! with them, and every loaded extension's per-frame update.
use super::{Editor, clip_panes::track_label};
use eframe::egui;
use repl_extension_api::{
    Frame,
    clips::Signature,
    tracks::{Audio, Click, Clip, Note, Track, Tracks},
};
use std::{cell::Cell, collections::HashMap, time::Instant};
use timeline_view::projection::View;

/// Every track of `view` with its clips, in project order; `names` holds the name of each
/// clip that has one, by its id.
pub(super) fn tracks(view: &View, names: &HashMap<&str, &str>) -> Vec<Track> {
    let mut places = 0..;
    view.tracks
        .iter()
        .map(|track| Track {
            id: track.id.clone(),
            label: track_label(track.index),
            plugins: track.plugin_names(),
            // The order `clip_panes::tracks` lists, which the Song's colors follow.
            place: (!track.audio_only()).then(|| places.next().unwrap_or_default()),
            admitted_to_mix: track.admitted_to_mix,
            clips: (track.clips.iter())
                .map(|clip| Clip {
                    start: clip.start,
                    end: clip.end,
                    muted: clip.muted,
                    name: (clip.stored.as_ref())
                        .and_then(|stored| names.get(stored.clip_id.as_str()))
                        .map_or_else(String::new, |name| (*name).to_owned()),
                    notes: (clip.notes.iter())
                        .map(|note| Note {
                            pitch: note.pitch,
                            channel: note.channel,
                            start: note.start,
                            end: note.end,
                        })
                        .collect(),
                    audio: clip.audio.as_ref().map(|audio| Audio {
                        path: audio.path.clone(),
                        read_seconds: audio.source_seconds(view.playhead),
                    }),
                })
                .collect(),
        })
        .collect()
}

/// `tracks` and `signatures` of `view` with the transport of `view`, which was read at
/// `read_at`; a pane adds its clicks to `clicks`.
pub(super) fn transport<'a>(
    view: &View,
    read_at: Instant,
    tracks: &'a [Track],
    signatures: &'a [Signature],
    clicks: &'a Cell<Vec<Click>>,
) -> Tracks<'a> {
    Tracks {
        tracks,
        signatures,
        end: view.end,
        playhead: view.playhead_after(read_at.elapsed().as_secs_f64()),
        playing: view.playing,
        repeat: view.loop_start.zip(view.loop_end),
        tempo: view.tempo,
        read_at,
        read_playhead: view.playhead,
        clicks,
    }
}

impl Editor {
    /// The tracks of `view`, with the names of the Pattern Song's clips.
    fn project_tracks(&self, view: &View) -> Vec<Track> {
        tracks(
            view,
            &super::track_overview::clip_names(&self.pattern_song.state),
        )
    }

    pub(super) fn tracks_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        frame: Frame<'_>,
        view: Option<&View>,
    ) {
        // A shorter-lived frame, so it can borrow the tracks.
        let mut frame = frame;
        let tracks = view.map_or_else(Vec::new, |view| self.project_tracks(view));
        let signatures = super::clip_panes::signatures(view);
        let clicks = Cell::default();
        frame.tracks =
            view.map(|view| transport(view, self.timeline_at, &tracks, &signatures, &clicks));
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        if let Some(view) = view {
            for click in clicks.take() {
                self.track_click(ui.ctx(), view, click);
            }
        }
    }

    /// Calls every loaded extension's update, after loading the DLLs whose panes are in
    /// the layout, so an extension runs while its pane is in a background tab.
    pub(super) fn update_extensions(&mut self, closing: bool, view: Option<&View>) {
        let dlls: Vec<String> = (self.layout.extension_instances().into_iter())
            .filter_map(|(name, _)| crate::extension::split(name).map(|(dll, _)| dll.to_owned()))
            .collect();
        for dll in dlls {
            // A DLL that fails to load shows its error where its pane is drawn.
            let _ = self.extensions.list(&dll);
        }
        let updates: Vec<_> = (self.extensions.updates().into_iter())
            .map(|(name, update)| (!closing && self.layout.has_extension_pane(&name), update))
            .collect();
        let tracks = view
            .filter(|_| updates.iter().any(|(open, _)| *open))
            .map(|view| self.project_tracks(view))
            .unwrap_or_default();
        let signatures = super::clip_panes::signatures(view);
        // An update draws nothing, so nothing is clicked.
        let clicks = Cell::default();
        let read =
            view.map(|view| transport(view, self.timeline_at, &tracks, &signatures, &clicks));
        for (open, update) in updates {
            update(open, read.as_ref().filter(|_| open));
        }
    }
}
