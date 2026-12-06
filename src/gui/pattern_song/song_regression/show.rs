//! A left click on a placement shows its pattern in the Event List the dock has with no track:
//! the pane takes the pattern's track, and its cursor the row of the placement's first event.
use crate::gui::clip_panes::event_list_regression::keys::drawn;
use crate::gui::dock::harness::Harness;
use eframe::egui::{epaint::Shape, Rect};

/// The Event List follows `track_id`, and its cursor's row shows `mbt` and `note`.
pub(super) fn check(
    harness: &Harness,
    track_id: &str,
    mbt: &str,
    note: &str,
) -> Result<(), String> {
    let key = (crate::extension::EVENT_LIST.to_owned(), None);
    let followed = harness.editor.clip_panes.track(&key);
    if followed != Some(track_id) {
        return Err(format!(
            "After the click the Event List follows {followed:?}, not {track_id}"
        ));
    }
    let (mut outlines, mut marks) = (vec![], vec![]);
    for shape in harness.shapes() {
        drawn(&shape.shape, &mut outlines, &mut marks);
    }
    let [cursor] = outlines[..] else {
        return Err(format!(
            "After the click the Event List draws {} cursor rows and {} marks",
            outlines.len(),
            marks.len()
        ));
    };
    let texts = texts_in(harness, cursor);
    if !texts.iter().any(|t| t == mbt) || !texts.iter().any(|t| t == note) {
        return Err(format!(
            "The cursor's row shows {texts:?}, not {mbt} and {note}"
        ));
    }
    Ok(())
}

/// The texts drawn inside `rect`, without the spaces that right-align the parts of MBT.
pub(super) fn texts_in(harness: &Harness, rect: Rect) -> Vec<String> {
    fn find(shape: &Shape, rect: Rect, found: &mut Vec<String>) {
        match shape {
            Shape::Text(text) => {
                let at = Rect::from_min_size(text.pos, text.galley.size()).center();
                if rect.contains(at) {
                    found.push(text.galley.text().replace(' ', ""));
                }
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, rect, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    for shape in harness.shapes() {
        find(&shape.shape, rect, &mut found);
    }
    found
}
