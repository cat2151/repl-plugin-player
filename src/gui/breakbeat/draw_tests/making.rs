//! The rows while the script makes the buffers again.
use super::{Pane, blocks, colors, framed, labels, row_frames};
use eframe::egui::epaint::Shape;

#[test]
fn while_making_every_row_has_a_frame_of_its_own_color() {
    let mut pane = Pane::new();
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(None, vec![]);
    let idle = colors(&row_frames(&shapes));
    assert_eq!(idle.len(), 5, "the slices have no row frame: {idle:?}");
    assert!(idle.iter().all(|c| *c == idle[0]));

    // Everything made again: the slices' row framed too, every frame in the making's color.
    let (shapes, _) = pane.draw_making(None, Some(&[]), vec![]);
    let made = colors(&row_frames(&shapes));
    assert_eq!(made.len(), 6, "{made:?}");
    assert!(made.iter().all(|c| *c == made[0] && *c != idle[0]));
    assert_eq!(blocks(&shapes, 24.0).len(), 4);

    // Only the drum phrase made again: the rest are frames of a third color with no contents.
    let unmade: Vec<String> = pane
        .buffers
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| name != "drum.mid")
        .collect();
    let (shapes, _) = pane.draw_making(None, Some(&unmade), vec![]);
    let frames = colors(&row_frames(&shapes));
    assert_eq!(frames[0], made[0]);
    assert_eq!(frames.len(), 6, "{frames:?}");
    assert!(frames[1..].iter().all(|c| *c == frames[1]));
    assert!(frames[1] != idle[0] && frames[1] != made[0]);
    assert!(blocks(&shapes, 24.0).is_empty());
    let lines = shapes
        .iter()
        .filter(|s| matches!(s, Shape::LineSegment { .. }))
        .count();
    assert_eq!(lines, 0, "no waveform is drawn");
    let names: Vec<String> = labels(&shapes).into_iter().map(|(text, _)| text).collect();
    assert_eq!(
        names,
        [
            "drum kit",
            "drum pattern",
            "to timeline",
            "Room",
            "Tape",
            "+",
            "drum.mid",
            "drum.wav",
            "drum-dry.wav",
            "chop.mid",
            "result.wav"
        ]
    );

    // A preview still has its frame.
    let (shapes, _) = pane.draw_making(Some("result.wav"), Some(&[]), vec![]);
    assert_eq!(framed(&shapes).len(), 2);
}

#[test]
fn rows_not_made_yet_have_their_places_while_making() {
    let mut pane = Pane::new();
    pane.buffers.retain(|(name, _)| name == "drum.mid");
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(None, vec![]);
    assert_eq!(row_frames(&shapes).len(), 1);
    let (shapes, _) = pane.draw_making(None, Some(&[]), vec![]);
    let frames = row_frames(&shapes);
    let heights: Vec<f32> = frames.iter().map(|(rect, _)| rect.height()).collect();
    assert_eq!(heights, [40.0, 56.0, 56.0, 24.0, 40.0, 56.0]);
    let colors = colors(&frames);
    assert!(
        colors[1..]
            .iter()
            .all(|c| *c == colors[1] && *c != colors[0])
    );
}
