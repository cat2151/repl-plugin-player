//! A right click on a placement comments it out: with `first` (C4, G4) at measure 1 of lane 1
//! and `second` (E4) at measure 1 of lane 2, a right click on lane 2's placement keeps it in
//! the Song but drawn faint, and `▶` plays C4 and G4 without E4. Another right click brings
//! E4 back, and the trash takes the placement out.
use super::{cell, hear, press_play, wheel, C4, E4, G4};
use crate::e2e_script::Script;
use crate::gui::dock::harness::{Harness, DEFAULT};
use eframe::egui::{epaint::Shape, vec2, PointerButton, Pos2};
use serde_json::{json, Value};

/// Leaves `first` alone at measure 1 of lane 1, the Song written and playing. `lane_1` is
/// measure 1 of lane 1 before any scroll.
pub(super) fn check(harness: &mut Harness, script: &Script, lane_1: Pos2) -> Result<(), String> {
    wheel(harness, lane_1, -200.0);
    let lane_2 = super::lane_name(harness, 2)?;
    let at = Pos2::new(lane_1.x, lane_2.center().y);
    let shown = ground_alpha(harness, at)?;
    harness.click(at, PointerButton::Secondary);
    let faint = ground_alpha(harness, at)?;
    wheel(harness, lane_1, 200.0);
    let song = &harness.editor.pattern_song.state;
    let placed = song.collection.placements.len();
    let written = song.song.as_ref().map(|s| s.clips.len());
    if placed != 2 || written != Some(1) {
        return Err(format!(
            "A right click left {placed} placements and {written:?} Song clips"
        ));
    }
    if faint >= shown {
        return Err(format!(
            "A commented-out placement is drawn with alpha {faint}, not below {shown}"
        ));
    }
    let without = heard_without_e4(harness, script)?;

    wheel(harness, lane_1, -200.0);
    harness.click(at, PointerButton::Secondary);
    wheel(harness, lane_1, 200.0);
    let written = (harness.editor.pattern_song.state.song.as_ref()).map(|s| s.clips.len());
    if written != Some(2) {
        return Err(format!("A second right click left {written:?} Song clips"));
    }
    cell(harness, script, "trace the plugin input")?;
    press_play(harness)?;
    let back = hear(harness, script, &[C4, E4, G4])?;

    wheel(harness, lane_1, -200.0);
    super::trash_placement(harness, at)?;
    wheel(harness, lane_1, 200.0);
    let song = &harness.editor.pattern_song.state;
    let placed = song.collection.placements.len();
    let written = song.song.as_ref().map(|s| s.clips.len());
    if placed != 1 || written != Some(1) {
        return Err(format!(
            "The trash left {placed} placements and {written:?} Song clips"
        ));
    }
    super::control(harness)?.log.event(
        "song_comment_out",
        json!({"shown": shown, "faint": faint, "without": without, "back": back}),
    )
}

/// `▶` with lane 2 commented out: C4 and G4 sound, E4 does not. G4 sounds half a measure
/// after the start, where E4 would have sounded.
fn heard_without_e4(harness: &mut Harness, script: &Script) -> Result<Value, String> {
    cell(harness, script, "trace the plugin input")?;
    press_play(harness)?;
    let ons = hear(harness, script, &[C4, G4])?;
    if ons[E4.to_string()].as_f64() >= Some(1.0) {
        return Err(format!("A commented-out E4 sounded: {ons}"));
    }
    Ok(ons)
}

/// The alpha of the ground of the card drawn at `at`, one measure of a pattern.
fn ground_alpha(harness: &mut Harness, at: Pos2) -> Result<u8, String> {
    fn find(shape: &Shape, at: Pos2) -> Option<u8> {
        match shape {
            // One measure of a card, as `builtin`'s `pattern_card::MEASURE`.
            Shape::Rect(r)
                if r.rect.contains(at) && (r.rect.size() - vec2(64.0, 30.0)).length() < 1.0 =>
            {
                Some(r.fill.a())
            }
            Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, at)),
            _ => None,
        }
    }
    harness.settle(DEFAULT);
    (harness.shapes().iter())
        .find_map(|s| find(&s.shape, at))
        .ok_or(format!("No card drawn at {at:?}"))
}
