//! An edit in the Event List of a Song clip goes into its pattern: with `first` at measures 1
//! and 3 of lane 1, a left click on measure 1 shows its C4 at the Event List's cursor, `p`
//! makes it A4, and the pattern, both Song clips (under the ids they had) and the Song played
//! again from measure 3 have A4 and no C4. One `Ctrl+Z` takes the edit back from all of them.
use super::super::pattern_list_regression::wait_pattern;
use super::{cell, drop_on, hear, show::texts_in, song_cell, C4};
use crate::e2e_script::Script;
use crate::gui::clip_panes::event_list_regression::keys::{drawn, press};
use crate::gui::dock::harness::{Harness, DEFAULT};
use eframe::egui::{Event, PointerButton};
use serde_json::Value;

const A4: u8 = 69;

/// Leaves the Song as it found it: `first` alone at measure 1 of lane 1, auditioned.
pub(super) fn check(harness: &mut Harness, script: &Script, first: u64) -> Result<(), String> {
    let (at_1, at_3) = (song_cell(harness, 1, 1)?, song_cell(harness, 1, 3)?);
    if drop_on(harness, first, at_3)? != 2 {
        return Err("A drop of the first pattern on measure 3 placed nothing".into());
    }
    harness.click(at_1, PointerButton::Primary);
    harness.settle(DEFAULT);
    let ids = song_clip_ids(harness);
    let (mut outlines, mut marks) = (vec![], vec![]);
    for shape in harness.shapes() {
        drawn(&shape.shape, &mut outlines, &mut marks);
    }
    let [row] = outlines[..] else {
        return Err(format!(
            "The Event List draws {} cursor rows",
            outlines.len()
        ));
    };
    let texts = texts_in(harness, row);
    if !texts.iter().any(|t| t == "1:1:0") || !texts.iter().any(|t| t == "C4") {
        return Err(format!("The cursor's row shows {texts:?}, not 1:1:0 C4"));
    }
    let pitches: Vec<u8> = (harness.editor.pattern_song.state.collection.pattern(first))
        .map(|p| p.notes().into_iter().map(|n| n.pitch).collect())
        .unwrap_or_default();
    harness.click(row.center(), PointerButton::Primary);
    let want: Vec<u8> = (pitches.iter())
        .map(|&p| if p == C4 { A4 } else { p })
        .collect();
    to_a4(harness)?;
    wait_pattern(harness, first, &want, "p A4 on C4 of the Song clip")?;
    if song_clip_ids(harness) != ids {
        return Err(format!(
            "The edit changed the Song clips {ids:?} to {:?}",
            song_clip_ids(harness)
        ));
    }
    clips_sound(harness, script, &ids, [A4, C4], "After p A4 on measure 1")?;
    // The copy to measure 3 is not on the undo history: one undo takes back the edit.
    press(harness, "Ctrl+Z")?;
    wait_pattern(harness, first, &pitches, "Ctrl+Z after p A4")?;
    clips_sound(harness, script, &ids, [C4, A4], "After Ctrl+Z")?;
    to_a4(harness)?;
    wait_pattern(harness, first, &want, "p A4 again")?;

    cell(harness, script, "trace the plugin input")?;
    harness.click(at_3, PointerButton::Primary);
    hear(harness, script, &want)?;
    let ons = cell(harness, script, "note-on seconds")?;
    let heard: Vec<u64> = (ons.as_array().into_iter().flatten())
        .filter_map(|on| on[1].as_u64())
        .collect();
    if heard.contains(&u64::from(C4)) {
        return Err(format!("Played again from measure 3: {ons}"));
    }
    let ids = song_clip_ids(harness);
    clips_sound(harness, script, &ids, [A4, C4], "Played again")?;

    super::trash_placement(harness, at_3)?;
    harness.click_text(&format!("Pattern {first}"), PointerButton::Primary)?;
    let placed: Vec<_> = (harness
        .editor
        .pattern_song
        .state
        .collection
        .placements
        .iter())
    .map(|p| (p.pattern, p.measure))
    .collect();
    if placed != [(first, 1)] {
        return Err(format!("After the edit: placements {placed:?}"));
    }
    Ok(())
}

fn song_clip_ids(harness: &Harness) -> Vec<String> {
    let song = harness.editor.pattern_song.state.song.iter();
    song.flat_map(|s| &s.clips).map(|c| c.id.clone()).collect()
}

/// `p` on the Event List's cursor row, with A4 typed.
fn to_a4(harness: &mut Harness) -> Result<(), String> {
    press(harness, "p")?;
    harness.frame(DEFAULT, vec![Event::Text("A4".into())]);
    press(harness, "Enter")
}

/// Each of the two Song clips `ids` on track 0 sounds `has` and not `not`.
fn clips_sound(
    harness: &mut Harness,
    script: &Script,
    ids: &[String],
    [has, not]: [u8; 2],
    what: &str,
) -> Result<(), String> {
    let clips = cell(harness, script, "track 0 clip pitches")?;
    let pitches = |id: &str| -> Vec<u64> {
        (clips[id].as_array().into_iter().flatten())
            .filter_map(Value::as_u64)
            .collect()
    };
    let wrong = (ids.iter()).find(|id| {
        let p = pitches(id);
        !p.contains(&u64::from(has)) || p.contains(&u64::from(not))
    });
    match (ids.len(), wrong) {
        (2, None) => Ok(()),
        _ => Err(format!(
            "{what} the Song clips {ids:?} on track 0 are {clips}"
        )),
    }
}
