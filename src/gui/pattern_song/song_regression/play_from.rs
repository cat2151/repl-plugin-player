//! A left click on a placement plays the Song from that measure: with `first` at measure 1
//! and `second` at measure 3 of lane 1, a click on measure 3 starts the playhead there,
//! `second`'s E4 sounds first, and `first`'s C4 only after the loop turns back to measure 1.
//! The same click shows `second` in an open Event List (`show`), which marks its row while
//! measure 3 plays (`follow`).
use super::{C4, E4, cell, drop_on, hear, song_cell};
use crate::e2e_script::Script;
use crate::gui::dock::harness::Harness;
use eframe::egui::PointerButton;

/// Where measure 3 starts at the case's tempo of 120.
const MEASURE_3: f64 = 4.0;
/// How long a measure sounds at 120.
const MEASURE: f64 = 2.0;

/// Leaves the Song as it found it: `first` alone at measure 1 of lane 1, auditioned.
pub(super) fn check(
    harness: &mut Harness,
    script: &Script,
    first: u64,
    second: u64,
) -> Result<(), String> {
    let at = song_cell(harness, 1, 3)?;
    if drop_on(harness, second, at)? != 2 {
        return Err("A drop on measure 3 of lane 1 placed nothing".into());
    }
    cell(harness, script, "trace the plugin input")?;
    harness.click(at, PointerButton::Primary);
    if harness.editor.pattern_song.state.song.is_none() {
        return Err("A click on a placement wrote no Song".into());
    }
    let playhead = cell(harness, script, "playhead seconds")?;
    let started = playhead
        .as_f64()
        .ok_or(format!("No playhead: {playhead}"))?;
    if !(MEASURE_3..MEASURE_3 + 0.5).contains(&started) {
        return Err(format!(
            "A click on measure 3 started the playhead at {started} s"
        ));
    }
    let track = (harness.editor.pattern_song.state.collection.pattern(second))
        .map(|p| p.container.clone())
        .ok_or(format!("No pattern {second}"))?;
    super::show::check(harness, &track, "3:1:0", "E4")?;
    super::follow::check(harness, script, "3:1:0", "E4")?;
    hear(harness, script, &[C4, E4])?;
    let ons = cell(harness, script, "note-on seconds")?;
    let first_on = |pitch: u8| {
        (ons.as_array().into_iter().flatten())
            .find(|on| on[1].as_u64() == Some(u64::from(pitch)))
            .and_then(|on| on[0].as_f64())
    };
    match (first_on(E4), first_on(C4)) {
        (Some(e4), Some(c4)) if c4 - e4 >= MEASURE - 0.1 => {}
        _ => {
            return Err(format!(
                "From measure 3, measure 1's C4 came within a measure of measure 3's E4: {ons}"
            ));
        }
    }
    super::trash_placement(harness, at)?;
    harness.click_text(&format!("Pattern {first}"), PointerButton::Primary)?;
    let song = &harness.editor.pattern_song.state;
    let placed: Vec<_> = (song.collection.placements.iter())
        .map(|p| (p.pattern, p.measure))
        .collect();
    let auditioned = song.audition.as_ref().map(|a| a.pattern);
    if placed != [(first, 1)] || auditioned != Some(first) {
        return Err(format!(
            "After the click on measure 3: placements {placed:?}, audition {auditioned:?}"
        ));
    }
    Ok(())
}
