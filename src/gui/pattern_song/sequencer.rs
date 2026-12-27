//! The Pattern Sequencer panes. Every pane shows the pattern the Pattern list or the Song last
//! opened, drawn from the pattern itself, so the grid stays while nothing sounds and after
//! the audition clip is gone. Keys and the mouse reach the same actions.
use crate::gui::{Editor, pane_inputs::PaneKey};
use eframe::egui;
use pattern_song::{TICKS_PER_BEAT, sequencer};
use repl_extension_api::{
    Frame, pattern_sequencer as api,
    step_sequencer::{Gesture, RowSet},
};
use serde_json::Value;
use std::{cell::Cell, collections::HashMap};
use timeline_view::projection::View;

mod act;
mod keys;
pub(in crate::gui) use keys::focused;

#[derive(Default)]
pub(in crate::gui) struct Sequencers {
    /// The pattern every pane shows.
    pub(in crate::gui) shown: Option<u64>,
    panes: HashMap<PaneKey, Kept>,
    /// The note sounded for listening, as `pattern-sequencer.js` returned it, until it is
    /// ended.
    listening: Option<Value>,
}

#[cfg(test)]
impl Sequencers {
    /// The cursor's pitch and step of each pane.
    pub(super) fn cursors(&self) -> Vec<(u8, usize)> {
        (self.panes.values())
            .map(|kept| (kept.pane.cursor(), kept.pane.step))
            .collect()
    }
}

/// What one pane keeps between frames.
#[derive(Default)]
struct Kept {
    pane: sequencer::Pane,
    gesture: Option<Gesture>,
    /// The pattern shown when the drag started.
    started: Option<u64>,
    /// The egui pass the pane was last drawn in.
    drawn: Option<u64>,
}

/// The id the pane's focus is on.
pub(in crate::gui) fn focus_id((name, id): &PaneKey) -> egui::Id {
    egui::Id::unique(("pattern-sequencer-focus", name, id))
}

impl Editor {
    pub(in crate::gui) fn pattern_sequencer_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        frame: Frame,
        view: Option<&View>,
    ) {
        let key: PaneKey = (name.to_owned(), id.map(str::to_owned));
        let focus = focus_id(&key);
        let tracks = crate::gui::clip_panes::tracks(view);
        let elapsed = self.timeline_at.elapsed().as_secs_f64();
        let beat = (view.filter(|view| view.playing)).map(|view| view.playhead_after(elapsed));
        let pass = ui.ctx().cumulative_pass_nr();
        let state = &self.pattern_song.state;
        let sequencers = &mut self.pattern_song.sequencers;
        if (sequencers.shown).is_some_and(|p| state.collection.pattern(p).is_none()) {
            sequencers.shown = None;
        }
        let kept = sequencers.panes.entry(key.clone()).or_default();
        kept.pane.follow(&state.collection);
        if let Some(pattern) = sequencers.shown {
            kept.pane.open(pattern);
        }
        // A drag cannot see its release while its pane is hidden, and ends when the pattern
        // changes under it.
        if kept.drawn.is_none_or(|drawn| drawn + 1 < pass) || kept.started != kept.pane.pattern {
            kept.gesture = None;
        }
        kept.drawn = Some(pass);
        for name in keys::take(ui, focus) {
            let kept = (self.pattern_song.sequencers.panes.get_mut(&key)).expect("kept above");
            // Escape drops a drag instead of reaching the pane.
            if name == keys::CANCEL && kept.gesture.take().is_some() {
                continue;
            }
            if let Some(action) = sequencer::Action::key(name) {
                self.pattern_sequencer_do(&key, action);
            }
        }
        let state = &self.pattern_song.state;
        let sequencers = &mut self.pattern_song.sequencers;
        let kept = (sequencers.panes.get_mut(&key)).expect("kept above");
        let pattern = (kept.pane.pattern).and_then(|p| state.collection.pattern(p));
        let playing = pattern.zip(beat).and_then(|(pattern, beat)| {
            let tick = (beat.max(0.0) * TICKS_PER_BEAT as f64) as u64;
            let through = state.playing(tick).pattern(pattern.id)?;
            Some((f64::from(through) * pattern.length() as f64) as u64)
        });
        if playing.is_some() {
            ui.ctx().request_repaint();
        }
        let shown =
            pattern.map(|p| sequencer::view(&mut kept.pane, p, kept.gesture.as_ref(), playing));
        let track = pattern.map_or(String::new(), |p| {
            let track = tracks.iter().find(|t| t.track_id == p.container);
            track.map_or_else(|| p.container.clone(), |t| t.label.clone())
        });
        let pattern_name = pattern.map_or(String::new(), |p| p.name.clone());
        let had_gesture = kept.gesture.is_some();
        let gesture = Cell::new(kept.gesture.take());
        let actions = Cell::default();
        let zoom = kept.pane.zoom as f32;
        let frame = Frame {
            pattern_sequencer: Some(api::PatternSequencerPane {
                grid: shown.as_ref().map(|shown| &shown.grid),
                bars: shown.as_ref().map_or(&[], |shown| &shown.bars),
                track: &track,
                pattern: &pattern_name,
                rows: shown.as_ref().map_or(RowSet::Chord, |shown| shown.rows),
                zoom,
                focus,
                gesture: &gesture,
                actions: &actions,
            }),
            ..frame
        };
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        let kept = (self.pattern_song.sequencers.panes.get_mut(&key)).expect("drawn above");
        kept.gesture = gesture.take();
        if kept.gesture.is_some() && !had_gesture {
            kept.started = kept.pane.pattern;
        }
        for action in actions.take() {
            self.pattern_sequencer_do(&key, action_of(action));
        }
    }
}

/// The pane's action as the model names it.
fn action_of(action: api::Action) -> sequencer::Action {
    match action {
        api::Action::Click { pitch, step } => sequencer::Action::Click { pitch, step },
        api::Action::Listen(pitch) => sequencer::Action::Listen(pitch),
        api::Action::Gesture(Gesture::Draw(points)) => sequencer::Action::Draw(points),
        api::Action::Gesture(Gesture::Resize { pitch, step, to }) => {
            sequencer::Action::ResizeTo { pitch, step, to }
        }
        api::Action::Rows(rows) => sequencer::Action::Rows(Some(sequencer::set(rows))),
        api::Action::Zoom(zoom) => sequencer::Action::Zoom(f64::from(zoom)),
    }
}
