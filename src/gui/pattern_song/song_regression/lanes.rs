//! Where the Song pane draws a lane and its cells, found by the drawn text.
use crate::gui::dock::harness::Harness;
use eframe::egui::{Pos2, Rect};

/// The drawn names of lane `n` (1-based), one per Song pane: a lane is named by its number,
/// in the column of the trash at the pane's bottom left, so the nearest `n` above each trash,
/// whose glyph boxes may overlap by a point. The measure numbers are right of that column.
pub(super) fn lane_names(harness: &Harness, n: usize) -> Vec<Rect> {
    let names = harness.text_rects(&n.to_string());
    let mut found: Vec<Rect> = (harness.text_rects("🗑").into_iter())
        .filter_map(|trash| {
            (names.iter())
                .filter(|r| r.left() < trash.right() && r.center().y < trash.top())
                .max_by(|a, b| a.top().total_cmp(&b.top()))
                .copied()
        })
        .collect();
    found.dedup();
    found
}

/// The drawn name of lane `n` (1-based) in the topmost Song pane.
pub(super) fn lane_name(harness: &Harness, n: usize) -> Result<Rect, String> {
    (lane_names(harness, n).into_iter().next()).ok_or(format!("The name of lane {n} is not drawn"))
}

/// The Song cell of lane `lane` (1-based) under the measure number `measure`.
pub(super) fn song_cell(harness: &Harness, lane: usize, measure: u32) -> Result<Pos2, String> {
    let lane = lane_name(harness, lane)?;
    let header = measure_number(harness, &lane, measure)?;
    Ok(Pos2::new(header.center().x, lane.center().y))
}

/// The drawn number of `measure` nearest above `lane`, a lane's drawn name.
pub(super) fn measure_number(harness: &Harness, lane: &Rect, measure: u32) -> Result<Rect, String> {
    (harness.text_rects(&measure.to_string()).into_iter())
        .filter(|r| r.bottom() <= lane.top() + 1.0 && r.left() > lane.right())
        .min_by(|a, b| (lane.top() - a.bottom()).total_cmp(&(lane.top() - b.bottom())))
        .ok_or(format!("No measure {measure} above {lane:?}"))
}
