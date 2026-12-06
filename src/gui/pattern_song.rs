//! The Pattern list and Song panes (ADR 0062). The patterns and the Song live here, in
//! memory; a click loops one pattern alone as a clip on its track, the existing editors edit
//! that clip, and each timeline read takes the clip's changed events back into the pattern.
//! The rest of the app calls in only through thin entries (ADR 0067).
mod action;
#[cfg(test)]
mod drag_tests;
#[cfg(test)]
mod draw_tests;
pub(super) mod keys;
#[cfg(test)]
mod keys_tests;
pub(crate) mod pattern_list_regression;
mod playing;
pub(crate) mod requests;
mod song;
pub(crate) mod song_regression;

use super::Editor;
use crate::{
    resources::Source,
    timeline::{projection::View, snapshot::ClipData},
};
use eframe::egui;
use pattern_song::{Collection, Event, MEASURE_TICKS, TICKS_PER_BEAT};
use repl_extension_api::{pattern_song as api, Frame};
use serde_json::{json, Value};
use std::{cell::Cell, collections::HashMap, sync::Arc};

static AUDITION: Source = Source::new(
    "src/pattern-audition.js",
    include_str!("../pattern-audition.js"),
);
static REMOVE: Source = Source::new(
    "src/pattern-remove.js",
    include_str!("../pattern-remove.js"),
);
static CONTAINER: Source = Source::new(
    "src/pattern-container.js",
    include_str!("../pattern-container.js"),
);

const STAGE: &str = "Pattern list";

pub(super) struct PatternSong {
    pub(super) collection: Collection,
    pub(super) audition: Option<Audition>,
    /// The clips the Song wrote, while they are on the timeline.
    pub(super) song: Option<song::Written>,
    /// The focus id of each pane, by name, as last drawn, with the pass it was drawn in.
    drawn: HashMap<String, (egui::Id, u64)>,
    /// The locale key of why the Song's last place, move or removal failed.
    error: Option<&'static str>,
    /// The one-based measures the Song repeats, both included, in place of the whole Song.
    pub(super) repeat: Option<(u32, u32)>,
}

impl Default for PatternSong {
    /// One lane, so a first drop needs no `+`.
    fn default() -> Self {
        let mut collection = Collection::default();
        collection.add_lane();
        Self {
            collection,
            audition: None,
            song: None,
            drawn: HashMap::new(),
            error: None,
            repeat: None,
        }
    }
}

impl PatternSong {
    /// Gives focus to the pane `name` when it was drawn in this pass or the one before; a
    /// closed pane takes nothing, and the focus stays.
    fn focus_pane(&self, ctx: &egui::Context, name: &str) {
        let pass = ctx.cumulative_pass_nr();
        let drawn = self.drawn.get(name).filter(|(_, at)| at + 1 >= pass);
        if let Some(&(id, _)) = drawn {
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
    }
}

/// The pattern looping now and its clip.
pub(super) struct Audition {
    pub(super) pattern: u64,
    pub(super) clip_id: String,
    /// The clip's events when they were last taken back.
    seen: Option<Arc<ClipData>>,
}

/// A clip's `midi` (`getClipUmpEvents`) as events; the JS runtime may give a word as `1.0`.
fn clip_events(midi: &Value) -> Vec<Event> {
    let events = midi["events"].as_array().into_iter().flatten();
    let number = |value: &Value| value.as_f64().map(|n| n as u64);
    events
        .filter_map(|event| {
            let words = event["words"].as_array()?;
            Some(Event {
                tick: number(&event["tick"])?,
                words: words
                    .iter()
                    .map(|w| number(w).unwrap_or(0) as u32)
                    .collect(),
            })
        })
        .collect()
}

/// `events` as a clip's events, ended by the NOOP at `length` that keeps the clip a pattern
/// long when an editor's write shrinks it to its last event.
fn clip_json(events: &[Event], length: u64) -> Vec<Value> {
    (events.iter())
        .map(|e| json!({"tick": e.tick, "words": e.words}))
        .chain([json!({"tick": length, "words": [0]})])
        .collect()
}

/// A new pattern's C4 on its first step, as the step sequencer places it.
fn first_note() -> Vec<Event> {
    let pitch = u32::from(::step_sequencer::MIDDLE_C) << 8;
    let step = MEASURE_TICKS / 16;
    vec![
        Event {
            tick: 0,
            words: vec![
                0x4090_0000 | pitch,
                u32::from(::step_sequencer::VELOCITY) << 16,
            ],
        },
        Event {
            tick: step,
            words: vec![0x4080_0000 | pitch, 0],
        },
    ]
}

impl Editor {
    /// The cell's `repl.patternSong.*` requests, once a frame.
    pub(super) fn take_pattern_song_requests(&mut self) {
        self.replace_requested_pattern_song();
        if requests::take_play() {
            self.play_song(1);
        }
    }

    /// After each timeline read: the edits made in the audition and Song clips go into their
    /// patterns, and the Song is written again at a changed tempo.
    pub(super) fn follow_timeline_in_pattern_song(&mut self) {
        self.write_back_pattern();
        self.write_back_song();
        self.follow_song_tempo();
    }

    /// Takes the audition clip's events back into its pattern when the last read changed them.
    fn write_back_pattern(&mut self) {
        let (Some(audition), Some(snapshot)) = (&mut self.pattern_song.audition, &self.timeline)
        else {
            return;
        };
        let Some(clip) = snapshot.heavy.clips.get(&audition.clip_id) else {
            // An undo can take back the clip's creation.
            self.pattern_song.audition = None;
            return;
        };
        if audition
            .seen
            .as_ref()
            .is_some_and(|seen| Arc::ptr_eq(seen, clip))
        {
            return;
        }
        audition.seen = Some(clip.clone());
        let collection = &mut self.pattern_song.collection;
        let Some(pattern) = collection.pattern(audition.pattern) else {
            return;
        };
        let events = pattern_song::from_clip(&clip_events(&clip.midi), pattern.length());
        // A whole read makes new `Arc`s of unchanged clips; `set_events` ignores those.
        let _ = collection.set_events(audition.pattern, events);
    }

    /// Loops `pattern` alone on its track, in place of the pattern looping before.
    pub(super) fn audition(&mut self, pattern: u64) {
        // The pattern looping now takes its last edits before its clip goes.
        self.refresh_timeline();
        let Some(p) = self.pattern_song.collection.pattern(pattern) else {
            return;
        };
        let events = clip_json(&p.events, p.length());
        // The Song's clips go too: the pattern sounds alone.
        let song = self.pattern_song.song.iter().flat_map(|s| &s.clips);
        let remove: Vec<&str> = (self.pattern_song.audition.iter())
            .map(|a| a.clip_id.as_str())
            .chain(song.map(|c| c.id.as_str()))
            .collect();
        let args = json!({"trackId": p.container, "events": events, "ticks": p.length(),
            "remove": remove});
        match self.eval_with_remove(&AUDITION, &args, STAGE) {
            Ok(output) => {
                let clip_id = match serde_json::from_str(&output) {
                    Ok(Value::String(id)) => id,
                    _ => output,
                };
                self.pattern_song.audition = Some(Audition {
                    pattern,
                    clip_id,
                    seen: None,
                });
                self.pattern_song.song = None;
            }
            Err(error) => self.error(STAGE, error),
        }
        self.refresh_timeline();
    }

    /// Calls `script` with `args` and the function of `pattern-remove.js`, which takes clips
    /// off the timeline without leaving their notes sounding.
    fn eval_with_remove(
        &mut self,
        script: &Source,
        args: &Value,
        stage: &str,
    ) -> Result<String, String> {
        let control = (self.control.as_mut()).ok_or_else(|| crate::i18n::t("m061").to_owned())?;
        let (script, remove) = (script.text()?, REMOVE.text()?);
        control.eval(&format!("({script})({args}, {remove})"), stage)
    }

    /// Takes the audition clip off the timeline, after its pattern was deleted.
    fn end_audition(&mut self) {
        let Some(audition) = self.pattern_song.audition.take() else {
            return;
        };
        let result = (self.control.as_mut())
            .ok_or_else(|| crate::i18n::t("m061").to_owned())
            .and_then(|control| {
                let remove = REMOVE.text()?;
                control.eval(&format!("({remove})({})", json!([audition.clip_id])), STAGE)
            });
        if let Err(error) = result {
            self.error(STAGE, error);
        }
        self.refresh_timeline();
    }

    /// Both panes take the same frame; each draws its part and both send their actions here.
    pub(super) fn pattern_song_pane(
        &mut self,
        ui: &mut eframe::egui::Ui,
        name: &str,
        id: Option<&str>,
        frame: Frame,
        view: Option<&View>,
    ) {
        let tracks = super::clip_panes::tracks(view);
        let elapsed = self.timeline_at.elapsed().as_secs_f64();
        let playing = (view.filter(|view| view.playing))
            .map(|view| view.playhead_after(elapsed).max(0.0))
            .map(|beat| (self.pattern_song).playing((beat * TICKS_PER_BEAT as f64) as u64))
            .unwrap_or_default();
        if playing != Default::default() {
            ui.ctx().request_repaint();
        }
        let collection = &self.pattern_song.collection;
        let patterns: Vec<_> = (collection.patterns.iter())
            .map(|p| api::PatternEntry {
                id: p.id,
                track_id: p.container.clone(),
                name: p.name.clone(),
                measures: p.meters.len() as u32,
                notes: (p.notes().into_iter())
                    .map(|n| api::PatternNote {
                        pitch: n.pitch,
                        start: n.start as f32 / MEASURE_TICKS as f32,
                        end: n.end as f32 / MEASURE_TICKS as f32,
                    })
                    .collect(),
                playing: playing.pattern(p.id),
            })
            .collect();
        let lanes: Vec<_> = (collection.lanes.iter())
            .map(|l| api::LaneEntry {
                id: l.id,
                name: l.name.clone(),
            })
            .collect();
        let placements: Vec<_> = (collection.placements.iter())
            .filter_map(|p| {
                let pattern = collection.pattern(p.pattern)?;
                Some(api::PlacementEntry {
                    id: p.id,
                    lane: p.lane,
                    pattern: p.pattern,
                    measure: p.measure,
                    measures: pattern.meters.len() as u32,
                    disabled: p.disabled,
                })
            })
            .collect();
        let removable = removable(&tracks, view, collection);
        let actions = Cell::default();
        let focus = keys::focus_id(name, id);
        let pass = ui.ctx().cumulative_pass_nr();
        (self.pattern_song.drawn).insert(name.to_owned(), (focus, pass));
        let keys = keys::take(ui, name, focus);
        let frame = Frame {
            pattern_song: Some(api::PatternSongPane {
                tracks: &tracks,
                removable: &removable,
                patterns: &patterns,
                auditioning: self.pattern_song.audition.as_ref().map(|a| a.pattern),
                lanes: &lanes,
                placements: &placements,
                playing_at: playing.measure,
                repeat: self.pattern_song.repeat,
                actions: &actions,
                focus,
                keys: &keys,
                error: self.pattern_song.error.map(crate::i18n::t),
            }),
            ..frame
        };
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        for action in actions.take() {
            self.pattern_song_action(ui.ctx(), action);
        }
    }

    /// Auditions `pattern` and shows its track in every open step sequencer from the first
    /// measure, where the audition clip is.
    fn open_pattern(&mut self, pattern: u64) {
        self.audition(pattern);
        let Some(p) = self.pattern_song.collection.pattern(pattern) else {
            return;
        };
        let track_id = p.container.clone();
        let keys: Vec<_> = (self.clip_panes.selections.keys())
            .filter(|(name, _)| name == crate::extension::STEP_SEQUENCER)
            .cloned()
            .collect();
        for key in keys {
            self.select_step_sequencer(key, track_id.clone(), Some(1));
        }
    }

    /// Shows the track of `pattern` in every open event list, with the cursor at the start of
    /// the one-based Song `measure`.
    fn show_in_event_lists(&mut self, pattern: u64, measure: u32) {
        let Some(p) = self.pattern_song.collection.pattern(pattern) else {
            return;
        };
        let tick = u64::from(measure.max(1) - 1) * MEASURE_TICKS;
        let beat = tick as f64 / TICKS_PER_BEAT as f64;
        self.clip_panes
            .show_in_event_lists(p.container.clone(), beat);
    }
}

/// The rows' tracks with no pattern and no clip on the timeline, while there are two rows or
/// more: the last row stays.
fn removable(
    tracks: &[repl_extension_api::clips::Track],
    view: Option<&View>,
    collection: &Collection,
) -> Vec<String> {
    if tracks.len() < 2 {
        return Vec::new();
    }
    let clipped = |id: &str| {
        (view.into_iter().flat_map(|v| &v.tracks)).any(|t| t.id == id && !t.clips.is_empty())
    };
    let patterned = |id: &str| collection.patterns.iter().any(|p| p.container == id);
    (tracks.iter())
        .map(|t| &t.track_id)
        .filter(|id| !clipped(id) && !patterned(id))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_events_read_words_written_as_floats() {
        let midi = json!({"tickResolution": 480, "events": [
            {"eventIndex": 0, "tick": 0, "words": [1083194368.0, 3355443200u32]},
            {"eventIndex": 1, "tick": 1920.0, "words": [0]}]});
        assert_eq!(
            clip_events(&midi),
            [
                Event {
                    tick: 0,
                    words: vec![0x4090_3c00, 0xc800_0000]
                },
                Event {
                    tick: 1920,
                    words: vec![0]
                }
            ]
        );
    }
}
