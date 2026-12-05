//! How `builtin/song` draws pattern 1, placed over two measures: one frame across both cells
//! with a bar line between them and the name at its top left, on its track's color below the
//! notes; fainter while commented out.
use super::{cell, Song};
use eframe::egui::{epaint::Shape, Color32, Pos2, Rect};

/// The first track's color, as `builtin`'s `pattern_card::track_color`.
const TRACK: Color32 = Color32::from_rgb(0xf9, 0x26, 0x72);

/// The shapes of a settled frame, with the middles of measures 1 and 2 of lane 1.
fn drawn(disabled: bool) -> (Vec<Shape>, Pos2, Pos2) {
    let mut song = Song::new();
    song.disabled = disabled;
    song.frame(vec![]);
    let (shapes, _) = song.frame(vec![]);
    let (one, two) = (cell("Lane 1", 1)(&shapes), cell("Lane 1", 2)(&shapes));
    (shapes, one, two)
}

/// Every frame drawn around `at`.
fn frames(shapes: &[Shape], at: Pos2) -> Vec<Rect> {
    (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::Rect(r) if r.stroke.width > 0.0 && r.rect.contains(at) => Some(r.rect),
            _ => None,
        })
        .collect()
}

/// The index and fill of the ground filling `rect`.
fn ground(shapes: &[Shape], rect: Rect) -> (usize, Color32) {
    let found = shapes
        .iter()
        .enumerate()
        .find_map(|(i, shape)| match shape {
            Shape::Rect(r) if r.rect == rect && r.fill.a() > 0 => Some((i, r.fill)),
            _ => None,
        });
    found.expect("no ground under the placement")
}

#[test]
fn a_placement_of_two_measures_is_one_frame_with_a_bar_line_and_its_name_on_its_color() {
    let (shapes, one, two) = drawn(false);
    let found = frames(&shapes, one);
    let [frame] = found[..] else {
        panic!("frames around measure 1: {found:?}");
    };
    assert!(frame.contains(two), "{frame:?} leaves measure 2 out");
    assert_eq!(frames(&shapes, two), [frame]);

    let bars: Vec<f32> = (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::LineSegment { points: [a, b], .. }
                if a.x == b.x && frame.contains(*a) && frame.contains(*b) =>
            {
                Some(a.x)
            }
            _ => None,
        })
        .collect();
    assert!(
        matches!(bars[..], [x] if one.x < x && x < two.x),
        "bar lines {bars:?} between {one:?} and {two:?}"
    );

    let name = shapes.iter().find_map(|shape| match shape {
        Shape::Text(t) if t.galley.text() == "Pattern 1" && frame.contains(t.pos) => Some(t.pos),
        _ => None,
    });
    let name = name.expect("no name in the frame");
    assert!((name - frame.min).length() < 8.0, "{name:?} in {frame:?}");

    let (at, fill) = ground(&shapes, frame);
    assert_eq!(fill, TRACK.gamma_multiply(0.18));
    // The notes, in the track's color, are drawn after the ground.
    let notes: Vec<usize> = (shapes.iter().enumerate())
        .filter_map(|(i, shape)| match shape {
            Shape::Rect(r) if frame.contains_rect(r.rect) && r.fill == TRACK => Some(i),
            _ => None,
        })
        .collect();
    assert_eq!(notes.len(), 2, "note onsets in {frame:?}");
    assert!(
        notes.iter().all(|&i| i > at),
        "ground {at}, notes {notes:?}"
    );
}

#[test]
fn a_commented_out_placement_is_drawn_fainter() {
    let alpha = |disabled| {
        let (shapes, one, _) = drawn(disabled);
        let frame = frames(&shapes, one)[0];
        ground(&shapes, frame).1.a()
    };
    let (shown, faint) = (alpha(false), alpha(true));
    assert!(faint < shown, "commented out {faint}, shown {shown}");
}
