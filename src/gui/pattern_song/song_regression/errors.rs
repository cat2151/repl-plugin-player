//! Failed drops on the Song pane: with `first` alone at measure 1 of lane 1, `second` dropped
//! there is not placed and why is drawn right of the trash; dropped on measure 2 it is placed
//! and the words go. Its placement dragged onto `first` stays at measure 2 with why drawn, and
//! the trash then takes it out, which clears the words again.
use super::{drop_on, song_cell, trash_placement};
use crate::gui::dock::harness::Harness;
use eframe::egui::Rect;

/// Leaves the Song as it found it: `first` alone at measure 1 of lane 1.
pub(super) fn check(harness: &mut Harness, second: u64) -> Result<(), String> {
    let measures = |harness: &Harness| {
        let c = &harness.editor.pattern_song.state.collection;
        (c.placements.iter()).map(|p| p.measure).collect::<Vec<_>>()
    };
    let (at_1, at_2) = (song_cell(harness, 1, 1)?, song_cell(harness, 1, 2)?);
    drop_on(harness, second, at_1)?;
    if measures(harness) != [1] {
        return Err(format!(
            "A drop over a placement left {:?}",
            measures(harness)
        ));
    }
    beside_trash(harness, "song_error_overlap")?;
    drop_on(harness, second, at_2)?;
    if measures(harness) != [1, 2] {
        return Err(format!("A drop on measure 2 left {:?}", measures(harness)));
    }
    none_drawn(harness, "A drop on measure 2")?;
    harness.drag(at_2, at_1);
    if measures(harness) != [1, 2] {
        return Err(format!(
            "A drag onto another placement left {:?}",
            measures(harness)
        ));
    }
    beside_trash(harness, "song_error_destination_used")?;
    trash_placement(harness, at_2)?;
    if measures(harness) != [1] {
        return Err(format!("The trash left {:?}", measures(harness)));
    }
    none_drawn(harness, "Taking a placement out")
}

/// The words of the locale `key`, drawn on the trash's row right of it.
fn beside_trash(harness: &Harness, key: &str) -> Result<Rect, String> {
    let words = crate::i18n::t(key);
    let trash = harness.text("🗑").ok_or("No trash in the Song pane")?;
    let drawn = harness.text_rects(words);
    let on_row = |r: &Rect| trash.y_range().contains(r.center().y) && r.left() >= trash.right();
    (drawn.iter().copied().find(on_row)).ok_or(format!(
        "{words:?} is not drawn right of the trash {trash:?}: {drawn:?}"
    ))
}

/// No words of a Song error are drawn after `what`.
fn none_drawn(harness: &Harness, what: &str) -> Result<(), String> {
    let keys = [
        "song_error_overlap",
        "song_error_destination_used",
        "song_error_missing_pattern",
        "song_error_missing_placement",
        "song_error_destination_lane",
        "song_error_lane_or_measure",
    ];
    match keys
        .into_iter()
        .find(|&key| harness.text(crate::i18n::t(key)).is_some())
    {
        Some(key) => Err(format!("After {what}, {:?} is drawn", crate::i18n::t(key))),
        None => Ok(()),
    }
}
