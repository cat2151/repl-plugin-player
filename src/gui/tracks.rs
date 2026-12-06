//! The project's tracks for the extensions that read the whole project: the panes drawn
//! with them, and every loaded extension's per-frame update.
use super::{clip_panes::track_label, Editor};
use crate::timeline::projection::View;
use eframe::egui;
use repl_extension_api::{
    tracks::{Audio, Clip, Note, Track, Tracks},
    Frame,
};
use std::time::Instant;

/// Every track of `view` with its clips, in project order.
pub(super) fn tracks(view: &View) -> Vec<Track> {
    view.tracks
        .iter()
        .map(|track| Track {
            id: track.id.clone(),
            label: track_label(track.index),
            admitted_to_mix: track.admitted_to_mix,
            clips: (track.clips.iter())
                .map(|clip| Clip {
                    start: clip.start,
                    end: clip.end,
                    muted: clip.muted,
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

/// `tracks` of `view` with the transport of `view`, which was read at `read_at`.
pub(super) fn transport<'a>(view: &View, read_at: Instant, tracks: &'a [Track]) -> Tracks<'a> {
    Tracks {
        tracks,
        playhead: view.playhead_after(read_at.elapsed().as_secs_f64()),
        playing: view.playing,
        repeat: view.loop_start.zip(view.loop_end),
        tempo: view.tempo,
        read_at,
        read_playhead: view.playhead,
    }
}

impl Editor {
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
        let tracks = view.map_or_else(Vec::new, tracks);
        frame.tracks = view.map(|view| transport(view, self.timeline_at, &tracks));
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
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
            .map(tracks)
            .unwrap_or_default();
        let read = view.map(|view| transport(view, self.timeline_at, &tracks));
        for (open, update) in updates {
            update(open, read.as_ref().filter(|_| open));
        }
    }
}
