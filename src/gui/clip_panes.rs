//! The track each MIDI clip pane follows, and the notes it is given each frame.
use super::{dock::Layout, pane_inputs::PaneKey, Editor};
use crate::{script_ui::ExtensionInput, timeline::projection::View};
use eframe::egui;
use repl_extension_api::{
    clips::{ClipPane, Note, Track},
    Frame,
};
use std::{cell::Cell, collections::HashMap};

/// The followed track id of each pane, by (view, instance).
#[derive(Default)]
pub(super) struct ClipPanes {
    selections: HashMap<PaneKey, String>,
    /// The position of each pane's track when last seen. A pane whose track id is gone,
    /// as after a restart, takes the track at that position once there is one.
    pub saved: HashMap<PaneKey, usize>,
}

impl ClipPanes {
    /// A script's choice replaces the saved position until its track is seen.
    pub fn apply_request(&mut self, view: String, instance: String, track_id: String) {
        let key = (view, Some(instance));
        self.saved.remove(&key);
        self.selections.insert(key, track_id);
    }

    /// Notes where each found track is, and moves each pane whose track id is gone to
    /// the track now at its saved position; `track_ids` are in project order.
    pub fn follow_places(&mut self, track_ids: &[String]) {
        for (key, track_id) in &self.selections {
            if let Some(index) = track_ids.iter().position(|id| id == track_id) {
                self.saved.insert(key.clone(), index);
            }
        }
        for (key, &index) in &self.saved {
            let found = (self.selections.get(key)).is_some_and(|id| track_ids.contains(id));
            if let (false, Some(id)) = (found, track_ids.get(index)) {
                self.selections.insert(key.clone(), id.clone());
            }
        }
    }

    /// Each pane takes the track at its saved position once there is one.
    pub fn forget_selections(&mut self) {
        self.selections.clear();
    }

    pub fn track(&self, key: &PaneKey) -> Option<&str> {
        self.selections.get(key).map(String::as_str)
    }

    pub fn sync(&mut self, layout: &Layout) {
        if self.selections.is_empty() && self.saved.is_empty() {
            return;
        }
        let instances = layout.extension_instances();
        let shown = |(name, id): &PaneKey| instances.contains(&(name.as_str(), id.as_deref()));
        self.selections.retain(|key, _| shown(key));
        self.saved.retain(|key, _| shown(key));
    }
}

/// The tracks a pane can follow: every track that is not only audio.
fn tracks(view: Option<&View>) -> Vec<Track> {
    let word = if crate::i18n::language() == "ja" {
        "トラック"
    } else {
        "Track"
    };
    let tracks = view.map_or(&[][..], |view| &view.tracks[..]);
    tracks
        .iter()
        .filter(|track| !track.audio_only())
        .map(|track| Track {
            track_id: track.id.clone(),
            label: format!("{word} {}", track.index),
        })
        .collect()
}

fn notes(view: &View, track_id: &str) -> Vec<Note> {
    let track = view.tracks.iter().find(|track| track.id == track_id);
    track
        .into_iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| !clip.muted && clip.audio.is_none())
        .flat_map(|clip| &clip.notes)
        .map(|note| Note {
            pitch: note.pitch,
            start: note.start,
            end: note.end,
        })
        .collect()
}

/// The distinct pitches of the track's unmuted MIDI clips, low to high.
pub(super) fn pitches(view: &View, track_id: &str) -> Vec<u8> {
    let mut pitches: Vec<_> = notes(view, track_id)
        .iter()
        .map(|note| note.pitch)
        .collect();
    pitches.sort_unstable();
    pitches.dedup();
    pitches
}

impl Editor {
    /// Opens the panes scripts asked for with what each starts with, then drops the
    /// selections of panes no longer in `layout`.
    pub(super) fn open_extension_requests(&mut self, layout: &mut Layout) {
        for (view, instance, input) in layout.open_requested_extensions() {
            match input {
                ExtensionInput::Scope(input) => {
                    self.scope_panes.apply_request(view, instance, input)
                }
                ExtensionInput::Track(track) => {
                    self.clip_panes.apply_request(view, instance, track)
                }
            }
        }
        self.sync_scope_panes(layout);
        self.clip_panes.sync(layout);
    }

    pub(super) fn clip_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        frame: Frame,
        view: Option<&View>,
    ) {
        let key = (name.to_owned(), id.map(str::to_owned));
        let tracks = tracks(view);
        let previous = self
            .clip_panes
            .selections
            .get(&key)
            .and_then(|selected| tracks.iter().position(|track| &track.track_id == selected));
        let selected = Cell::new(previous);
        let notes = match (view, previous) {
            (Some(view), Some(index)) => notes(view, &tracks[index].track_id),
            _ => Vec::new(),
        };
        let elapsed = self.timeline_at.elapsed().as_secs_f64();
        let frame = Frame {
            active_notes: frame.active_notes,
            range: frame.range,
            language: frame.language,
            audio: None,
            clips: Some(ClipPane {
                tracks: &tracks,
                selected: &selected,
                notes: &notes,
                playhead: view.map_or(0.0, |view| view.playhead_after(elapsed)),
                playing: view.is_some_and(|view| view.playing),
                repeat: view.and_then(|view| view.loop_start.zip(view.loop_end)),
            }),
        };
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        if selected.get() != previous {
            match selected.get().and_then(|index| tracks.get(index)) {
                Some(track) => {
                    let ids = &self.scope_panes.track_ids;
                    if let Some(index) = ids.iter().position(|id| *id == track.track_id) {
                        self.clip_panes.saved.insert(key.clone(), index);
                    }
                    (self.clip_panes.selections).insert(key, track.track_id.clone())
                }
                None => {
                    self.clip_panes.saved.remove(&key);
                    self.clip_panes.selections.remove(&key)
                }
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_whose_track_id_is_gone_takes_the_track_at_its_position() {
        let key = ("builtin/note-flow".to_owned(), Some("bass".to_owned()));
        let mut before = ClipPanes::default();
        before.apply_request(key.0.clone(), "bass".into(), "track_1".into());
        before.follow_places(&["track_0".into(), "track_1".into()]);
        assert_eq!(before.saved, HashMap::from([(key.clone(), 1)]));

        let mut after = ClipPanes {
            saved: before.saved,
            ..ClipPanes::default()
        };
        after.follow_places(&["track_6".into()]);
        assert_eq!(after.track(&key), None);
        after.follow_places(&["track_6".into(), "track_7".into()]);
        assert_eq!(after.track(&key), Some("track_7"));
    }
}
