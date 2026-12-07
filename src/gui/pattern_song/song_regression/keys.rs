//! The Song pane's keys: with `first` alone at measure 1 of lane 1 and `second` (E4)
//! auditioned, a click on the empty measure 2 of lane 1 puts the cursor there, `l l j h` moves
//! it to measure 3 of lane 2, `f` places `second` there and `Ctrl+ArrowRight` moves it to
//! measure 4 with the cursor. A click on it plays E4 from measure 4; after `Ctrl+/` the same
//! click plays no E4. With the editor focused, `l f Delete` leave the Song alone; back on the
//! cell, `Delete` takes the placement out.
use super::{cell, control, hear, lane_name, song_cell, wheel, E4};
use crate::e2e_script::Script;
use crate::gui::clip_panes::event_list_regression::keys::press;
use crate::gui::dock::harness::{Harness, DEFAULT};
use eframe::egui::{self, epaint::Shape, Color32, PointerButton, Pos2, Rect};
use serde_json::json;

/// Where the Song's columns are, taken before any scroll: measure 1's offset from the left of
/// a lane's name, and the width of a measure.
struct Columns {
    offset: f32,
    pitch: f32,
}

impl Columns {
    /// The lane and measure of the cell whose middle is at `at`.
    fn cell(&self, harness: &Harness, at: Pos2) -> Option<(usize, u32)> {
        (1..=3).find_map(|lane| {
            let label = lane_name(harness, lane).ok()?;
            if (label.center().y - at.y).abs() > self.pitch / 4.0 {
                return None;
            }
            let from = at.x - (label.left() + self.offset);
            Some((lane, (from / self.pitch).round() as u32 + 1))
        })
    }
}

/// Leaves the Song as it found it: `first` alone at measure 1 of lane 1, written and playing.
/// `lane_1` is measure 1 of lane 1 before any scroll.
pub(super) fn check(
    harness: &mut Harness,
    script: &Script,
    lane_1: Pos2,
    second: u64,
) -> Result<(), String> {
    // The engine is ready, as `App::ui` finds it after startup.
    harness.editor.startup.update(true, false);
    let label = lane_name(harness, 1)?;
    let columns = Columns {
        offset: lane_1.x - label.left(),
        pitch: song_cell(harness, 1, 2)?.x - lane_1.x,
    };
    let expect = |harness: &mut Harness, keys: &str, lane: usize, measure| {
        let at = cursor(harness)?.ok_or(format!("After {keys}: no cursor is drawn"))?;
        match columns.cell(harness, at.center()) {
            Some(found) if found == (lane, measure) => Ok(at),
            found => Err(format!(
                "After {keys}: the cursor is on {found:?}, not lane {lane} measure {measure}"
            )),
        }
    };
    harness.click_text(&format!("Pattern {second}"), PointerButton::Primary)?;
    if cursor(harness)?.is_some() {
        return Err("A cursor is drawn before any click on the Song".into());
    }
    let empty = song_cell(harness, 1, 2)?;
    harness.click(empty, PointerButton::Primary);
    expect(harness, "a click", 1, 2)?;
    for key in ["l", "l", "j", "h"] {
        press(harness, key)?;
    }
    expect(harness, "l l j h", 2, 3)?;
    let lane_2 = harness.editor.pattern_song.state.collection.lanes[1].id;
    press(harness, "f")?;
    let placed = |harness: &Harness| {
        let c = &harness.editor.pattern_song.state.collection;
        (c.placements.iter())
            .map(|p| (p.lane, p.measure, p.pattern, p.disabled))
            .collect::<Vec<_>>()
    };
    let first = placed(harness)[0];
    if placed(harness) != [first, (lane_2, 3, second, false)] {
        return Err(format!("f left {:?}", placed(harness)));
    }
    press(harness, "Ctrl+ArrowRight")?;
    if placed(harness) != [first, (lane_2, 4, second, false)] {
        return Err(format!("Ctrl+ArrowRight left {:?}", placed(harness)));
    }
    let at = expect(harness, "Ctrl+ArrowRight", 2, 4)?.center();

    cell(harness, script, "trace the plugin input")?;
    harness.click(at, PointerButton::Primary);
    let sounded = hear(harness, script, &[E4])?;
    press(harness, "Ctrl+/")?;
    if placed(harness) != [first, (lane_2, 4, second, true)] {
        return Err(format!("Ctrl+/ left {:?}", placed(harness)));
    }
    cell(harness, script, "trace the plugin input")?;
    harness.click(at, PointerButton::Primary);
    // Measure 4 lasts two seconds at the tempo of 120.
    super::listen(harness, 2500)?;
    let silent = cell(harness, script, "note-ons")?;
    if silent[E4.to_string()].as_f64() >= Some(1.0) {
        return Err(format!("A commented-out E4 sounded: {silent}"));
    }

    harness.click_text(&format!("Pattern {second}"), PointerButton::Primary)?;
    let before = placed(harness);
    let editor = egui::Id::unique("script_text");
    (harness.ctx).memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    for key in ["l", "f", "Delete"] {
        press(harness, key)?;
    }
    if placed(harness) != before {
        return Err(format!(
            "l f Delete in the editor changed {before:?} to {:?}",
            placed(harness)
        ));
    }
    if cursor(harness)?.is_some() {
        return Err("The cursor is drawn while the editor has focus".into());
    }
    harness.click(at, PointerButton::Primary);
    press(harness, "Delete")?;
    if placed(harness) != [first] {
        return Err(format!("Delete left {:?}", placed(harness)));
    }
    wheel(harness, lane_1, 200.0);
    control(harness)?
        .log
        .event("song_keys", json!({"sounded": sounded, "silent": silent}))
}

/// The cursor's frame drawn in the next settled frame.
fn cursor(harness: &mut Harness) -> Result<Option<Rect>, String> {
    fn find(shape: &Shape, found: &mut Vec<Rect>) {
        match shape {
            Shape::Rect(r)
                if r.stroke.color == Color32::LIGHT_BLUE
                    && r.stroke.width == 2.0
                    && r.fill == Color32::TRANSPARENT =>
            {
                found.push(r.rect)
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, found)),
            _ => {}
        }
    }
    harness.settle(DEFAULT);
    let mut found = vec![];
    for shape in harness.shapes() {
        find(&shape.shape, &mut found);
    }
    match &found[..] {
        [] => Ok(None),
        [one] => Ok(Some(*one)),
        _ => Err(format!(
            "{} cursor frames are drawn: {found:?}",
            found.len()
        )),
    }
}
