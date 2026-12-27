//! What a Pattern Sequencer action does. An edit goes into the clip that sounds the shown
//! pattern, chosen by its id: the pattern's audition clip or one of its Song clips while it
//! plays, otherwise the clip of an audition started for it. The timeline read after takes
//! the edit into the pattern, and from a Song clip into the pattern's other clips (ADR 0065).
use crate::{
    gui::{Editor, pane_inputs::PaneKey},
    resources::Source,
};
use pattern_song::{TICKS_PER_BEAT, clip_events, sequencer};
use serde_json::{Value, json};
use step_sequencer::Event;

static SCRIPT: Source = Source::new(
    "src/pattern-sequencer.js",
    include_str!("../../../pattern-sequencer.js"),
);

const STAGE: &str = "Pattern Sequencer";

/// How far past the read playhead the engine may already have delivered the clip's events:
/// the audio blocks it rendered before the playhead moved, and the time of the call.
const DELIVERED_AHEAD_SECONDS: f64 = 0.1;

impl Editor {
    /// Applies `action` to the pane `key` and carries out what it asks.
    pub(super) fn pattern_sequencer_do(&mut self, key: &PaneKey, action: sequencer::Action) {
        if let Err(error) = self.try_pattern_sequencer_do(key, action) {
            self.error(STAGE, error);
        }
    }

    fn try_pattern_sequencer_do(
        &mut self,
        key: &PaneKey,
        action: sequencer::Action,
    ) -> Result<(), String> {
        let sequencers = &self.pattern_song.sequencers;
        let Some(pattern) = (sequencers.panes.get(key)).and_then(|kept| kept.pane.pattern) else {
            return Ok(());
        };
        let edits = action.edits();
        if edits || action == sequencer::Action::Undo {
            // The open history step of a render would refuse the edit (ADR 0076). Taking the
            // render's track back puts the timeline back too, so the clip is read after.
            self.eval_sequencer("repl.render.cancel()")?;
        }
        let clip_id = match edits {
            true => Some(self.sounding_clip(pattern)?),
            false => None,
        };
        let state = &self.pattern_song.state;
        let p = (state.collection.pattern(pattern)).ok_or("The pattern is gone")?;
        let clip = match &clip_id {
            Some(id) => {
                let snapshot = self.timeline.as_ref().ok_or("No timeline")?;
                let data = (snapshot.heavy.clips.get(id)).ok_or(format!("No clip {id}"))?;
                sequencer::events(&clip_events(&data.midi))
            }
            None => sequencer::events(&p.events),
        };
        let kept = (self.pattern_song.sequencers.panes.get_mut(key)).expect("checked above");
        let effects = sequencer::apply(&mut kept.pane, p, &clip, action)?;
        if effects == sequencer::Effects::default() {
            return Ok(());
        }
        let track_id = p.container.clone();
        let mut args = json!({"trackId": track_id, "clipId": clip_id, "events": clip.len(),
            "undo": effects.undo, "stop": effects.stop});
        if let Some(edit) = &effects.write {
            let add: Vec<Value> = (edit.add.iter())
                .map(|e| json!({"tick": e.tick, "words": e.words}))
                .collect();
            args["write"] = json!({"remove": edit.remove, "add": add});
            let offs = self.cut_notes(pattern, &clip, &edit.apply(&clip));
            args["noteOffs"] = json!(offs);
        }
        if effects.stop_listen || effects.listen.is_some() {
            args["silence"] = self.pattern_song.sequencers.listening.take().into();
        }
        if let Some(listen) = effects.listen {
            args["listen"] = note(listen);
        }
        if let Some(tick) = effects.play {
            args["play"] = self.play_from(pattern, tick)?.into();
        }
        let code = format!("({})({args})", SCRIPT.text()?);
        let sounding = self.eval_sequencer(&code)?;
        let sounding = serde_json::from_str(&sounding).unwrap_or(Value::Null);
        if !sounding.is_null() {
            self.pattern_song.sequencers.listening = Some(sounding);
        }
        if effects.write.is_some() || effects.undo {
            self.refresh_timeline();
        }
        Ok(())
    }

    fn eval_sequencer(&mut self, code: &str) -> Result<String, String> {
        let control = (self.control.as_mut()).ok_or_else(|| crate::i18n::t("m061").to_owned())?;
        control.eval(code, STAGE)
    }

    /// The clip an edit of `pattern` goes into: the clip that sounds it while the transport
    /// plays, else the clip of an audition started for it.
    fn sounding_clip(&mut self, pattern: u64) -> Result<String, String> {
        self.refresh_timeline();
        let snapshot = self.timeline.as_ref().ok_or("No timeline")?;
        let on_timeline = |id: &String| snapshot.heavy.clips.contains_key(id);
        let state = &self.pattern_song.state;
        if snapshot.light["state"]["isPlaying"] == true {
            let audition = (state.audition.iter())
                .filter(|a| a.pattern == pattern)
                .map(|a| &a.clip_id);
            let song = (state.song.iter().flat_map(|s| &s.clips))
                .filter(|c| c.pattern == pattern)
                .map(|c| &c.id);
            if let Some(id) = audition.chain(song).find(|id| on_timeline(id)) {
                return Ok(id.clone());
            }
        }
        self.audition(pattern);
        let audition = self.pattern_song.state.audition.as_ref();
        (audition.filter(|a| a.pattern == pattern))
            .map(|a| a.clip_id.clone())
            .ok_or_else(|| "The pattern could not be auditioned".into())
    }

    /// The notes of `before` the edit to `after` cut while the playback may have delivered
    /// them: none while `pattern` is not under the playhead.
    fn cut_notes(&self, pattern: u64, before: &[Event], after: &[Event]) -> Vec<Value> {
        let Some(snapshot) = &self.timeline else {
            return Vec::new();
        };
        let view = snapshot.project();
        let state = &self.pattern_song.state;
        let length = state.collection.pattern(pattern).map_or(0, |p| p.length());
        let tick = (view.playhead.max(0.0) * TICKS_PER_BEAT as f64) as u64;
        let through = (state.playing(tick).pattern(pattern)).filter(|_| view.playing);
        let Some(through) = through else {
            return Vec::new();
        };
        let at = (f64::from(through) * length as f64) as u64;
        let ahead = DELIVERED_AHEAD_SECONDS * view.tempo / 60.0 * TICKS_PER_BEAT as f64;
        let spans = sequencer::delivered(at, ahead.ceil() as u64, length);
        (sequencer::note_offs(before, after, &spans).into_iter())
            .map(note)
            .collect()
    }

    /// The timeline's seconds to play `pattern` from its `tick`: its audition, started for it
    /// when another pattern or the Song is on the timeline, loops from its tick 0.
    fn play_from(&mut self, pattern: u64, tick: u64) -> Result<f64, String> {
        let auditioned = |editor: &Self| {
            (editor.pattern_song.state.audition.as_ref()).is_some_and(|a| a.pattern == pattern)
        };
        if !auditioned(self) {
            self.audition(pattern);
            if !auditioned(self) {
                return Err("The pattern could not be auditioned".into());
            }
        }
        let snapshot = self.timeline.as_ref().ok_or("No timeline")?;
        let tempo = snapshot.light["state"]["tempo"]
            .as_f64()
            .ok_or("No tempo")?;
        Ok(tick as f64 / TICKS_PER_BEAT as f64 * 60.0 / tempo)
    }
}

fn note(listen: sequencer::Listen) -> Value {
    json!({"pitch": listen.pitch, "group": listen.group, "channel": listen.channel})
}
