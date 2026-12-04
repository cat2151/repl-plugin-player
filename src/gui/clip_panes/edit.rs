//! Changes a pane asks for to its track's events, made in the project as one undoable step,
//! and the undo of the project's last step.
use super::super::Editor;
use super::rows::rows;
use crate::{resources::Source, timeline::projection::View};
use repl_extension_api::clips::Change;
use serde_json::{json, Value};
use std::collections::BTreeMap;

static EDIT: Source = Source::new(
    "src/event-list-edit.js",
    include_str!("../../event-list-edit.js"),
);

/// The stored events each clip loses (by index) and gains (tick and words), keyed by clip
/// id; none when a change names a row whose stored event is unknown. A new tick moves from
/// the row's tick by the beats moved, in the clip's ticks.
fn plan(view: &View, track_id: &str, changes: &[Change]) -> Option<Value> {
    let rows = rows(view, track_id);
    let mut clips: BTreeMap<&str, (Vec<usize>, Vec<Value>)> = BTreeMap::new();
    for change in changes {
        let (row, added) = match change {
            Change::Remove(row) => (*row, None),
            Change::Set { row, beat, words } | Change::Insert { row, beat, words } => {
                (*row, Some((*beat, words)))
            }
        };
        let (clip, event) = rows.get(row)?;
        let stored = clip.stored.as_ref()?;
        let tick = event.tick?;
        let (removed, adds) = clips.entry(&stored.clip_id).or_default();
        if !matches!(change, Change::Insert { .. }) {
            removed.push(event.index);
        }
        if let Some((beat, words)) = added {
            let moved = ((beat - event.beat) * stored.tick_resolution as f64).round() as i64;
            let tick = u64::try_from(i64::try_from(tick).ok()? + moved).ok()?;
            adds.push(json!({"tick": tick, "words": words}));
        }
    }
    let clips: Vec<_> = clips
        .into_iter()
        .map(|(clip_id, (mut remove, add))| {
            // Removing from the back keeps the indices still to remove.
            remove.sort_unstable_by(|a, b| b.cmp(a));
            remove.dedup();
            json!({"clipId": clip_id, "remove": remove, "add": add})
        })
        .collect();
    Some(json!({ "clips": clips }))
}

impl Editor {
    /// Makes `changes` to the events of the track `track_id`, as rows of `view`, then reads
    /// the timeline again. Changes naming a row without a stored event are dropped.
    pub(super) fn edit(&mut self, view: &View, track_id: &str, changes: Vec<Change>) {
        let Some(args) = plan(view, track_id, &changes) else {
            return;
        };
        self.run_edit(args);
    }

    /// Undoes the project's last step, if any, then reads the timeline again.
    pub(super) fn undo(&mut self) {
        self.run_edit(json!({"undo": true}));
    }

    fn run_edit(&mut self, args: Value) {
        let result = match (self.control.as_mut(), EDIT.text()) {
            (None, _) => Err(crate::i18n::t("m061").to_owned()),
            (_, Err(error)) => Err(error),
            (Some(control), Ok(script)) => {
                control.eval(&format!("({script})({args})"), "Event List edit")
            }
        };
        if let Err(error) = result {
            self.error(crate::i18n::t("pane_event_list"), error);
        }
        self.refresh_timeline();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two clips of 480 ticks per quarter at 120 BPM and 48 kHz: the second starts at beat 2.
    #[test]
    fn changes_become_removals_and_ticks_in_their_clips() {
        let on = |pitch: u32| json!([0x4090_0000 | pitch << 8, 0xC800_0000u32]);
        let off = |pitch: u32| json!([0x4080_0000 | pitch << 8, 0]);
        let clip = |id: &str, position: u32, events: &[(u32, Value)]| {
            let midi: Vec<_> = events
                .iter()
                .enumerate()
                .map(|(i, (tick, words))| json!({"eventIndex":i,"tick":tick,"words":words}))
                .collect();
            json!({"clipId":id,"clipType":"midi","positionSamples":position,
                "durationSamples":96000,"sourceOffsetSamples":0,
                "midi":{"tickResolution":480,"events":midi}})
        };
        let view_clip = |id: &str, events: &[(u32, Value)]| {
            let events: Vec<_> = (events.iter())
                .map(|(tick, words)| json!({"sample": tick * 50, "words": words}))
                .collect();
            json!({"clipId": id, "events": events})
        };
        let first = [(0, on(60)), (130, on(62)), (240, off(60)), (370, off(62))];
        let second = [(0, on(64)), (240, off(64))];
        let snapshot = json!({"sampleRate":48000,"state":{"tempo":120},
            "tracks":[{"trackIndex":0,"nodes":[],"clips":[
                clip("track_0::clip_1", 0, &first), clip("track_0::clip_2", 48000, &second)]}],
            "view":{"tempos":[],"signatures":[],"tracks":[{"trackId":"t0","clips":[
                view_clip("track_0::clip_1", &first), view_clip("track_0::clip_2", &second)]}]}});
        let view = crate::timeline::projection::project(&snapshot);
        let quarter = 1.0 / 480.0;

        let changes = [
            Change::Set {
                row: 1,
                beat: 120.0 * quarter,
                words: vec![1],
            },
            Change::Remove(0),
            Change::Remove(2),
            Change::Insert {
                row: 4,
                beat: 2.5,
                words: vec![2],
            },
            Change::Remove(5),
        ];
        assert_eq!(
            plan(&view, "t0", &changes),
            Some(json!({"clips":[
                {"clipId":"track_0::clip_1","remove":[2,1,0],"add":[{"tick":120,"words":[1]}]},
                {"clipId":"track_0::clip_2","remove":[1],"add":[{"tick":240,"words":[2]}]}]}))
        );
        assert_eq!(plan(&view, "t0", &[Change::Remove(6)]), None);
    }
}
