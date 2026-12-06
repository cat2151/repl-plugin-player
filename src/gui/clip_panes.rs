//! The track each MIDI clip pane follows, and the notes it is given each frame.
//! The rest of the app calls in only through thin entries (ADR 0067).
use super::{dock::Layout, pane_inputs::PaneKey, Editor};
use crate::{script_ui::ExtensionInput, timeline::projection::View};
use eframe::egui;
use repl_extension_api::{
    clips::{note_span, ClipPane, Note, Signature, Track, TrackPitches},
    Frame,
};
use std::{cell::Cell, collections::HashMap};

mod audition;
mod edit;
#[cfg(test)]
mod event_list_draw_tests;
pub(super) mod event_list_keys;
#[cfg(test)]
mod event_list_keys_tests;
pub(crate) mod event_list_regression;
#[cfg(test)]
mod note_flow_draw_tests;
pub(crate) mod note_flow_regression;
mod rows;
pub(crate) mod step_sequencer;
#[cfg(test)]
mod step_sequencer_draw_tests;
#[cfg(test)]
mod step_sequencer_keys_tests;
pub(crate) mod step_sequencer_regression;
#[cfg(test)]
mod tests;
mod transport;

pub(super) use step_sequencer::{
    focus_id as step_sequencer_focus, focused as step_sequencer_focused, keep as keep_step_view,
    kept as step_view, StepPane,
};

use rows::events;

const PERCUSSION_CHANNEL: u8 = 9;

/// The followed track id of each pane, by (view, instance).
#[derive(Default)]
pub(super) struct ClipPanes {
    pub(super) selections: HashMap<PaneKey, String>,
    /// The position of each pane's track when last seen. A pane whose track id is gone,
    /// as after a restart, takes the track at that position once there is one.
    pub saved: HashMap<PaneKey, usize>,
    /// The notes an event list sounds now, until they are stopped.
    sounding: Option<audition::Sounding>,
    /// Where the playback an event list started stops by itself.
    ending: Option<transport::Ending>,
    /// What each step sequencer pane keeps between frames.
    pub(super) steps: HashMap<PaneKey, StepPane>,
    /// The track and beat every open event list is to show, until the panes are next synced.
    showing: Option<(String, f64)>,
    /// The beat each event list puts its cursor on when it is next drawn.
    reveals: HashMap<PaneKey, f64>,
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

    /// Every open event list shows `track_id` with its cursor at `beat` from its next frame.
    pub fn show_in_event_lists(&mut self, track_id: String, beat: f64) {
        self.showing = Some((track_id, beat));
    }

    pub fn sync(&mut self, layout: &Layout) {
        let showing = self.showing.take();
        if self.selections.is_empty() && self.saved.is_empty() && showing.is_none() {
            return;
        }
        let instances = layout.extension_instances();
        if let Some((track_id, beat)) = showing {
            let lists = instances
                .iter()
                .filter(|(name, _)| *name == crate::extension::EVENT_LIST);
            for &(name, id) in lists {
                let key = (name.to_owned(), id.map(str::to_owned));
                self.saved.remove(&key);
                self.selections.insert(key.clone(), track_id.clone());
                self.reveals.insert(key, beat);
            }
        }
        let shown = |(name, id): &PaneKey| instances.contains(&(name.as_str(), id.as_deref()));
        self.selections.retain(|key, _| shown(key));
        self.saved.retain(|key, _| shown(key));
        self.reveals.retain(|key, _| shown(key));
    }
}

/// The tracks a pane can follow: every track that is not only audio.
pub(super) fn tracks(view: Option<&View>) -> Vec<Track> {
    let tracks = view.map_or(&[][..], |view| &view.tracks[..]);
    tracks
        .iter()
        .filter(|track| !track.audio_only())
        .map(|track| Track {
            track_id: track.id.clone(),
            label: track_label(track.index),
        })
        .collect()
}

fn track_label(index: usize) -> String {
    let word = if crate::i18n::language() == "ja" {
        "トラック"
    } else {
        "Track"
    };
    format!("{word} {index}")
}

pub(super) fn track_pitches(view: Option<&View>, elapsed: f64) -> Vec<TrackPitches> {
    let Some(view) = view else {
        return Vec::new();
    };
    let now = view.playing.then(|| view.playhead_after(elapsed));
    let repeat = view.loop_start.zip(view.loop_end);
    view.tracks
        .iter()
        .map(|track| {
            let mut melodic = [0; 128];
            let mut percussion = [0; 12];
            let mut active_classes = 0;
            let mut active_lowest: Option<u8> = None;
            for note in track_notes(track) {
                if note.channel == PERCUSSION_CHANNEL {
                    percussion[usize::from(note.pitch % 12)] += 1;
                } else {
                    melodic[usize::from(note.pitch)] += 1;
                    if now.is_some_and(|now| {
                        note_span(note.start, note.end, repeat)
                            .is_some_and(|(on, off)| on <= now && now < off)
                    }) {
                        active_classes |= 1 << (note.pitch % 12);
                        active_lowest =
                            Some(active_lowest.map_or(note.pitch, |low| low.min(note.pitch)));
                    }
                }
            }
            TrackPitches {
                label: track_label(track.index),
                melodic,
                percussion,
                active_classes,
                active_lowest,
            }
        })
        .collect()
}

fn track_notes(
    track: &crate::timeline::projection::Track,
) -> impl Iterator<Item = &crate::timeline::projection::Note> {
    track
        .clips
        .iter()
        .filter(|clip| !clip.muted && clip.audio.is_none())
        .flat_map(|clip| &clip.notes)
}

/// Same channel-10 convention as Track Scales, over unmuted MIDI clips.
pub(super) fn is_drum_track(view: &View, track_id: &str) -> bool {
    view.tracks
        .iter()
        .find(|track| track.id == track_id)
        .is_some_and(|track| {
            let mut channels = track_notes(track).map(|note| note.channel);
            channels.next() == Some(PERCUSSION_CHANNEL)
                && channels.all(|channel| channel == PERCUSSION_CHANNEL)
        })
}

pub(super) fn notes(view: &View, track_id: &str) -> Vec<Note> {
    let track = view.tracks.iter().find(|track| track.id == track_id);
    track
        .into_iter()
        .flat_map(track_notes)
        .map(|note| Note {
            pitch: note.pitch,
            start: note.start,
            end: note.end,
        })
        .collect()
}

fn signatures(view: Option<&View>) -> Vec<Signature> {
    let signatures = view.map_or(&[][..], |view| &view.signatures[..]);
    signatures
        .iter()
        .map(|signature| Signature {
            start: signature.start,
            numerator: signature.numerator,
            denominator: signature.denominator,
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
        let inputs = layout.open_requested_extensions();
        if !inputs.is_empty() {
            self.apply_extension_inputs(inputs);
            self.follow_input_places();
        }
    }

    pub(super) fn sync_extension_inputs(&mut self, layout: &Layout) {
        self.sync_scope_panes(layout);
        self.clip_panes.sync(layout);
    }

    pub(super) fn apply_extension_inputs(
        &mut self,
        selections: impl IntoIterator<Item = (String, String, ExtensionInput)>,
    ) {
        for (view, instance, input) in selections {
            match input {
                ExtensionInput::Scope(input) => {
                    self.scope_panes.apply_request(view, instance, input)
                }
                ExtensionInput::Comparison(endpoints) => {
                    self.apply_comparison_input(view, instance, endpoints);
                }
                ExtensionInput::Track(track) => {
                    self.clip_panes.apply_request(view, instance, track)
                }
                ExtensionInput::StepSequencer { track, measure } => {
                    self.select_step_sequencer((view, Some(instance)), track, measure)
                }
            }
        }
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
        let (notes, events) = match (view, previous) {
            (Some(view), Some(index)) => {
                let track_id = &tracks[index].track_id;
                (notes(view, track_id), events(view, track_id))
            }
            _ => (Vec::new(), Vec::new()),
        };
        let signatures = signatures(view);
        let requests = Cell::default();
        let focus = event_list_keys::focus_id(name, id);
        let keys = match name == crate::extension::EVENT_LIST {
            true => event_list_keys::take(ui, focus),
            false => Vec::new(),
        };
        let elapsed = self.timeline_at.elapsed().as_secs_f64();
        let reveal = self.clip_panes.reveals.remove(&key);
        let frame = Frame {
            step_sequencer: None,
            pattern_song: None,
            active_notes: frame.active_notes,
            range: frame.range,
            language: frame.language,
            audio: None,
            track_pitches: &[],
            signal_graph: None,
            voicevox: None,
            audio_comparison: None,
            clips: Some(ClipPane {
                tracks: &tracks,
                selected: &selected,
                notes: &notes,
                events: &events,
                signatures: &signatures,
                playhead: view.map_or(0.0, |view| view.playhead_after(elapsed)),
                playing: view.is_some_and(|view| view.playing),
                repeat: view.and_then(|view| view.loop_start.zip(view.loop_end)),
                requests: &requests,
                focus,
                keys: &keys,
                reveal,
            }),
        };
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        let shown = previous.map(|index| tracks[index].track_id.as_str());
        if let (Some(view), Some(track_id)) = (view, shown) {
            for request in requests.take() {
                self.request(ui.ctx(), view, track_id, request);
            }
        }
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
