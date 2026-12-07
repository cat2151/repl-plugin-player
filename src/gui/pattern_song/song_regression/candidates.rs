//! `E` on the placement of `first` auditions it and brings an open step sequencer from track 1
//! to its track 0. `l l` and `Escape` hand the focus to the Pattern list, whose `j` auditions
//! the next pattern, `second`, and whose `f` hands the focus back to the Song's cursor, where
//! `f` places `second`; `Delete` takes it out again.
use super::{cell, control, hear, song_cell, C4, E4};
use crate::gui::clip_panes::event_list_regression::keys::press;
use crate::gui::dock::harness::{Harness, DEFAULT};
use crate::{
    e2e_script::Script,
    extension::{PATTERN_LIST, SONG},
    gui::pattern_song::keys::focus_id,
};
use eframe::egui::PointerButton;
use serde_json::json;

/// Leaves the Song as it found it: `first` alone at measure 1 of lane 1.
pub(super) fn check(
    harness: &mut Harness,
    script: &Script,
    first: u64,
    second: u64,
) -> Result<(), String> {
    // The cell is taken before the step sequencer's pane moves the Song.
    harness.click(song_cell(harness, 1, 1)?, PointerButton::Primary);
    cell(harness, script, "open steps on track 1")?;
    harness.settle(DEFAULT);
    let steps = cell(harness, script, "song-steps track")?;
    if steps.as_f64() != Some(1.0) {
        return Err(format!("The opened step sequencer shows track {steps}"));
    }
    cell(harness, script, "trace the plugin input")?;
    press(harness, "e")?;
    let auditioned = |harness: &Harness| {
        (harness.editor.pattern_song.state.audition.as_ref()).map(|a| a.pattern)
    };
    if auditioned(harness) != Some(first) {
        return Err(format!(
            "e auditioned {:?}, not {first}",
            auditioned(harness)
        ));
    }
    let edited = hear(harness, script, &[C4])?;
    let steps = cell(harness, script, "song-steps track")?;
    // The JS runtime may give the index as `0.0`.
    if steps.as_f64() != Some(0.0) {
        return Err(format!("After e the step sequencer shows track {steps}"));
    }
    cell(harness, script, "close steps")?;
    harness.settle(DEFAULT);

    let focused = |harness: &Harness, name| {
        let id = focus_id(name, None);
        harness.ctx.memory(|memory| memory.has_focus(id))
    };
    for key in ["l", "l", "Escape"] {
        press(harness, key)?;
    }
    if !focused(harness, PATTERN_LIST) {
        return Err("Escape left the Pattern list without focus".into());
    }
    cell(harness, script, "trace the plugin input")?;
    press(harness, "j")?;
    if auditioned(harness) != Some(second) {
        return Err(format!(
            "j auditioned {:?}, not {second}",
            auditioned(harness)
        ));
    }
    let next = hear(harness, script, &[E4])?;
    press(harness, "f")?;
    if !focused(harness, SONG) {
        return Err("f in the Pattern list left the Song without focus".into());
    }
    let placed = |harness: &Harness| {
        let c = &harness.editor.pattern_song.state.collection;
        let lane = |id| c.lanes.iter().position(|l| l.id == id);
        (c.placements.iter())
            .map(|p| (lane(p.lane), p.measure, p.pattern))
            .collect::<Vec<_>>()
    };
    let alone = [(Some(0), 1, first)];
    press(harness, "f")?;
    if placed(harness) != [alone[0], (Some(0), 3, second)] {
        return Err(format!("f in the Song left {:?}", placed(harness)));
    }
    press(harness, "Delete")?;
    if placed(harness) != alone {
        return Err(format!("Delete left {:?}", placed(harness)));
    }
    control(harness)?
        .log
        .event("song_candidates", json!({"edited": edited, "next": next}))
}
