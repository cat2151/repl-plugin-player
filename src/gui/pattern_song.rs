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
pub(crate) mod requests;
mod sequencer;
#[cfg(test)]
mod sequencer_draw_tests;
pub(crate) mod sequencer_flow_regression;
pub(crate) mod sequencer_regression;
#[cfg(test)]
mod sequencer_tests;
mod song;
pub(crate) mod song_regression;
pub(crate) mod source_regression;

use super::Editor;
use crate::resources::Source;
use eframe::egui;
use pattern_song::{MEASURE_TICKS, State, TICKS_PER_BEAT};
use repl_extension_api::{Frame, pattern_song as api};
pub(super) use sequencer::{
    focus_id as pattern_sequencer_focus, focused as pattern_sequencer_focused,
};
use serde_json::{Value, json};
use std::{cell::Cell, collections::HashMap};
use timeline_view::projection::View;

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

#[derive(Default)]
pub(super) struct PatternSong {
    pub(super) state: State,
    pub(super) sequencers: sequencer::Sequencers,
    /// The focus id of each pane, by name, as last drawn, with the pass it was drawn in.
    drawn: HashMap<String, (egui::Id, u64)>,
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

impl Editor {
    /// The cell's `repl.patternSong.*` requests, once a frame.
    pub(super) fn take_pattern_song_requests(&mut self) {
        self.restore_requested_pattern_song();
        self.replace_requested_pattern_song();
        if requests::take_play() {
            self.play_song(1);
        }
    }

    /// After each timeline read: the edits made in the audition and Song clips go into their
    /// patterns, and the Song is written again at a changed tempo.
    pub(super) fn follow_timeline_in_pattern_song(&mut self) {
        if let Some(snapshot) = &self.timeline {
            (self.pattern_song.state).write_back_audition(&snapshot.heavy.clips);
        }
        self.write_back_song();
        self.follow_song_tempo();
    }

    /// Loops `pattern` alone on its track, in place of the pattern looping before.
    pub(super) fn audition(&mut self, pattern: u64) {
        // The pattern looping now takes its last edits before its clip goes.
        self.refresh_timeline();
        // The Song's clips go too: the pattern sounds alone.
        let Some(args) = self.pattern_song.state.audition_args(pattern) else {
            return;
        };
        match self.eval_with_remove(&AUDITION, &args, STAGE) {
            Ok(output) => {
                let clip_id = match serde_json::from_str(&output) {
                    Ok(Value::String(id)) => id,
                    _ => output,
                };
                self.pattern_song.state.auditioned(pattern, clip_id);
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
        let Some(audition) = self.pattern_song.state.audition.take() else {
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
            .map(|beat| (self.pattern_song.state).playing((beat * TICKS_PER_BEAT as f64) as u64))
            .unwrap_or_default();
        if playing != Default::default() {
            ui.ctx().request_repaint();
        }
        let state = &self.pattern_song.state;
        let collection = &state.collection;
        let patterns = pattern_song::pattern_entries(collection, &playing);
        let scenes = pattern_song::scene_entries(collection, &playing);
        let lanes = pattern_song::lane_entries(collection);
        let placements = pattern_song::placement_entries(collection);
        let track_ids: Vec<&str> = tracks.iter().map(|t| t.track_id.as_str()).collect();
        let removable = pattern_song::removable(&track_ids, view, collection);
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
                auditioning: state.audition.as_ref().map(|a| a.pattern),
                scenes: &scenes,
                auditioning_scene: state.song.as_ref().and_then(|s| s.scene),
                lanes: &lanes,
                placements: &placements,
                playing_at: playing.measure,
                repeat: state.repeat,
                actions: &actions,
                focus,
                keys: &keys,
                error: state.error.map(crate::i18n::t),
            }),
            ..frame
        };
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        for action in actions.take() {
            self.pattern_song_action(ui.ctx(), action);
        }
    }

    /// Auditions `pattern`, shows it in every Pattern Sequencer, and shows its track in every
    /// open step sequencer from the first measure, where the audition clip is.
    fn open_pattern(&mut self, pattern: u64) {
        self.audition(pattern);
        let Some(p) = self.pattern_song.state.collection.pattern(pattern) else {
            return;
        };
        let track_id = p.container.clone();
        self.pattern_song.sequencers.shown = Some(pattern);
        let keys: Vec<_> = (self.clip_panes.selections.keys())
            .filter(|(name, _)| name == crate::extension::STEP_SEQUENCER)
            .cloned()
            .collect();
        for key in keys {
            self.select_step_sequencer(key, track_id.clone(), Some(1), serde_json::Value::Null);
        }
    }

    /// Shows the track of `pattern` in every open event list, with the cursor at the start of
    /// the one-based Song `measure`.
    fn show_in_event_lists(&mut self, pattern: u64, measure: u32) {
        let Some(p) = self.pattern_song.state.collection.pattern(pattern) else {
            return;
        };
        let tick = u64::from(measure.max(1) - 1) * MEASURE_TICKS;
        let beat = tick as f64 / TICKS_PER_BEAT as f64;
        self.clip_panes
            .show_in_event_lists(p.container.clone(), beat);
    }
}
