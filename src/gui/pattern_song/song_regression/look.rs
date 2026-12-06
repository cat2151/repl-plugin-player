//! A placement the user made with `+` and a drop is framed with its name at the frame's top
//! left, as cat-smf-editor draws one.
use crate::gui::dock::harness::Harness;
use eframe::egui::{epaint::Shape, Pos2, Rect};

/// Where the Song's frame for a placement puts its name, from the frame's top left.
const NAME_AT: eframe::egui::Vec2 = eframe::egui::vec2(4.0, 2.0);

/// `pattern`'s name is drawn at the top left of the smallest frame around `at`.
pub(super) fn name_at_top_left(harness: &Harness, pattern: u64, at: Pos2) -> Result<(), String> {
    fn find(shape: &Shape, at: Pos2, found: &mut Vec<Rect>) {
        match shape {
            Shape::Rect(r) if r.stroke.width > 0.0 && r.rect.contains(at) => found.push(r.rect),
            Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, at, found)),
            _ => {}
        }
    }
    let mut frames = vec![];
    for shape in harness.shapes() {
        find(&shape.shape, at, &mut frames);
    }
    let frame = (frames.into_iter())
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .ok_or(format!("No frame around {at:?}"))?;
    let name = format!("Pattern {pattern}");
    let names = harness.text_rects(&name);
    if (names.iter()).any(|r| (r.min - (frame.min + NAME_AT)).length() < 0.5) {
        return Ok(());
    }
    Err(format!(
        "{name:?} is not at the top left of {frame:?}: {names:?}"
    ))
}
