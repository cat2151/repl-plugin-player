//! Step sequencer panes. `repl.stepSequencer` holds each pane's state; the GUI keeps the
//! pane's track in step with it, turns the pane's keys and mouse into actions run as
//! `repl.stepSequencer.do`, and draws the grid from the last timeline read.
use super::super::{pane_inputs::PaneKey, Editor};
use crate::{extension::STEP_SEQUENCER, timeline::projection::View};
use eframe::egui;
use model::view;
use repl_extension_api::{step_sequencer as api, Frame};
use serde_json::{json, Value};
use std::cell::Cell;

mod keys;
pub(crate) mod model;
pub(in crate::gui) use keys::focused;

/// What a pane keeps between frames.
#[derive(Default)]
pub(in crate::gui) struct StepPane {
    pub(in crate::gui) gesture: Option<api::Gesture>,
    /// [`view::Shown::content`] when the drag started.
    started: u64,
    /// The egui pass the pane was last drawn in.
    drawn: Option<u64>,
    /// The track the GUI and `repl.stepSequencer` last agreed on.
    synced: Option<String>,
    /// Every call sent for the pane, as JS.
    #[cfg(test)]
    pub(in crate::gui) sent: Vec<String>,
}

/// The id the pane's focus is on.
pub(in crate::gui) fn focus_id((name, id): &PaneKey) -> egui::Id {
    egui::Id::unique(("step-sequencer-focus", name, id))
}

/// The name `repl.stepSequencer` knows the pane by: its instance, or the view's name.
fn instance((name, id): &PaneKey) -> &str {
    id.as_deref().unwrap_or(name)
}

/// What the step sequencer pane `key` keeps across restarts; `None` for other panes.
pub(in crate::gui) fn kept(key: &PaneKey) -> Option<view::Kept> {
    (key.0 == STEP_SEQUENCER).then(|| view::kept(instance(key)))?
}

pub(in crate::gui) fn keep(key: &PaneKey, kept: &view::Kept) {
    if key.0 == STEP_SEQUENCER {
        view::keep(instance(key), kept);
    }
}

fn action(action: &api::Action) -> Value {
    let cell = |&(pitch, step): &(u8, usize)| json!({"pitch": pitch, "step": step});
    match action {
        api::Action::Click { pitch, step } => json!({"click": cell(&(*pitch, *step))}),
        api::Action::Listen(pitch) => json!({ "listen": pitch }),
        api::Action::Gesture(api::Gesture::Draw(points)) => {
            json!({"draw": points.iter().map(cell).collect::<Vec<_>>()})
        }
        api::Action::Gesture(api::Gesture::Resize { pitch, step, to }) => {
            json!({"resize": {"pitch": pitch, "step": step, "toStep": to}})
        }
        api::Action::Page { next: true } => json!("page-next"),
        api::Action::Page { next: false } => json!("page-prev"),
        api::Action::Boundary { end, delta } => {
            let side = if *end { "b" } else { "a" };
            let way = if *delta > 0 { "next" } else { "prev" };
            json!(format!("{side}-{way}"))
        }
        api::Action::Loop => json!("loop"),
        api::Action::Solo => json!("solo"),
        api::Action::Rows(set) => json!({"rows": view::set_name(*set)}),
        api::Action::Zoom(zoom) => json!({ "zoom": zoom }),
    }
}

impl Editor {
    /// Shows `track` and `measure` in the pane `key`, as `openExtension` asked.
    pub(in crate::gui) fn select_step_sequencer(
        &mut self,
        key: PaneKey,
        track: String,
        measure: Option<u32>,
    ) {
        self.clip_panes.saved.remove(&key);
        self.clip_panes
            .selections
            .insert(key.clone(), track.clone());
        let target = json!({"trackId": track, "measure": measure});
        self.clip_panes.steps.entry(key.clone()).or_default().synced = Some(track);
        self.step_call(&key, "select", &target);
    }

    /// Runs `repl.stepSequencer.<api>(instance, argument)`; the timeline is read again after.
    fn step_call(&mut self, key: &PaneKey, api: &str, argument: &Value) {
        let instance = serde_json::to_string(instance(key)).expect("a string serializes");
        let code = format!("repl.stepSequencer.{api}({instance}, {argument})");
        #[cfg(test)]
        self.clip_panes
            .steps
            .entry(key.clone())
            .or_default()
            .sent
            .push(code.clone());
        let result = match self.control.as_mut() {
            Some(control) => control.eval(&code, "Step Sequencer"),
            None => Err(crate::i18n::t("m061").to_owned()),
        };
        if let Err(error) = result {
            self.error(crate::i18n::t("pane_step_sequencer"), error);
        }
        self.refresh_timeline();
    }

    /// Takes the track a script chose, or tells the script the track the GUI chose.
    fn sync_step_track(&mut self, key: &PaneKey, tracks: &[repl_extension_api::clips::Track]) {
        let chosen = view::track_id(instance(key));
        let shown = self.clip_panes.selections.get(key).cloned();
        let pane = self.clip_panes.steps.entry(key.clone()).or_default();
        if let Some(track) = chosen.filter(|track| Some(track) != pane.synced.as_ref()) {
            pane.synced = Some(track.clone());
            self.clip_panes.selections.insert(key.clone(), track);
        } else if let Some(track) =
            (shown.clone()).filter(|track| Some(track) != pane.synced.as_ref())
        {
            pane.synced = Some(track.clone());
            self.step_call(key, "select", &json!({ "trackId": track }));
        } else if shown.is_none() {
            if let Some(track) = tracks.first() {
                (self.clip_panes.selections).insert(key.clone(), track.track_id.clone());
            }
        }
    }

    pub(in crate::gui) fn step_sequencer_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        frame: Frame,
        view: Option<&View>,
    ) {
        let key: PaneKey = (name.to_owned(), id.map(str::to_owned));
        let focus = focus_id(&key);
        let tracks = super::tracks(view);
        self.sync_step_track(&key, &tracks);
        let pass = ui.ctx().cumulative_pass_nr();
        let pane = self.clip_panes.steps.entry(key.clone()).or_default();
        // A drag cannot see its release while its pane is hidden.
        if pane.drawn.is_none_or(|drawn| drawn + 1 < pass) {
            pane.gesture = None;
        }
        pane.drawn = Some(pass);
        if ui.memory(|memory| memory.has_focus(focus)) {
            keys::note_focus(ui.ctx(), focus);
            for name in ui.input_mut(keys::take) {
                let pane = self.clip_panes.steps.get_mut(&key).unwrap();
                // Escape drops a drag instead of reaching the pane.
                if name == keys::CANCEL && pane.gesture.take().is_some() {
                    continue;
                }
                self.step_call(&key, "do", &json!(name));
            }
        }
        let track = self.clip_panes.selections.get(&key).cloned();
        let elapsed = self.timeline_at.elapsed().as_secs_f64();
        let playhead = view
            .filter(|view| view.playing)
            .map(|view| view.playhead_after(elapsed));
        if playhead.is_some() {
            ui.ctx().request_repaint();
        }
        let pane = self.clip_panes.steps.get_mut(&key).unwrap();
        let read = |gesture: Option<&api::Gesture>| match (&self.timeline, &track) {
            (Some(snapshot), Some(track)) => Some(view::shown(
                instance(&key),
                snapshot,
                track,
                gesture,
                playhead,
            )),
            _ => None,
        };
        let mut shown = read(pane.gesture.as_ref());
        // A drag ends when the track, the measure or the clip changes under it.
        if pane.gesture.is_some() && shown.as_ref().map(|s| s.content) != Some(pane.started) {
            pane.gesture = None;
            shown = read(None);
        }
        let hints = keys::hints();
        let hints = api::Keys {
            previous: &hints[0],
            next: &hints[1],
            first: &hints[2],
            last: &hints[3],
            looping: &hints[4],
            solo: &hints[5],
            rows: &hints[6],
        };
        let previous = track
            .as_ref()
            .and_then(|track| tracks.iter().position(|t| t.track_id == *track));
        let selected = Cell::new(previous);
        let had_gesture = pane.gesture.is_some();
        let gesture = Cell::new(pane.gesture.take());
        let actions = Cell::default();
        let error = shown.as_ref().and_then(|shown| shown.error.as_deref());
        let error = error.or((self.timeline.is_none()).then_some(self.timeline_error.as_str()));
        let frame = Frame {
            step_sequencer: Some(api::StepSequencerPane {
                tracks: &tracks,
                selected: &selected,
                grid: shown.as_ref().and_then(|shown| shown.grid.as_ref()),
                measure: shown.as_ref().map_or(1, |s| s.measure),
                previous_page: shown.as_ref().is_some_and(|s| s.previous_page),
                next_page: shown.as_ref().is_some_and(|s| s.next_page),
                first: shown.as_ref().map_or(1, |s| s.first),
                last: shown.as_ref().map_or(1, |s| s.last),
                looping: shown.as_ref().is_some_and(|s| s.looping),
                solo: shown.as_ref().is_none_or(|s| s.solo),
                rows: shown.as_ref().map_or(api::RowSet::Chord, |s| s.rows),
                zoom: shown.as_ref().map_or(1.0, |s| s.zoom),
                error: error.filter(|error| !error.is_empty()),
                focus,
                keys: &hints,
                gesture: &gesture,
                actions: &actions,
            }),
            ..frame
        };
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        let pane = self.clip_panes.steps.get_mut(&key).unwrap();
        pane.gesture = gesture.take();
        if pane.gesture.is_some() && !had_gesture {
            pane.started = shown.as_ref().map_or(0, |s| s.content);
        }
        for action in actions.take() {
            match action {
                api::Action::Zoom(zoom) => view::set_zoom(instance(&key), zoom),
                action => self.step_call(&key, "do", &self::action(&action)),
            }
        }
        if selected.get() != previous {
            self.select_step_track(&key, selected.get().map(|i| tracks[i].track_id.clone()));
        }
    }

    /// The track picked in the pane; the next frame tells the script.
    fn select_step_track(&mut self, key: &PaneKey, track: Option<String>) {
        let Some(track) = track else {
            return;
        };
        let ids = &self.scope_panes.track_ids;
        if let Some(index) = ids.iter().position(|id| *id == track) {
            self.clip_panes.saved.insert(key.clone(), index);
        }
        self.clip_panes.selections.insert(key.clone(), track);
    }
}
