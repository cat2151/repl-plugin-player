//! The row of the drums without the effects, `drum-dry.wav`, before and after it is made.
use super::{Pane, label, labels, row_frames, wav};
use crate::gui::breakbeat::Asked;
use eframe::egui::{self, PointerButton, Pos2, epaint::Shape};
use std::sync::Arc;

const DRY: &str = "drum-dry.wav";

fn below(at: Pos2) -> Pos2 {
    at + egui::vec2(60.0, 20.0)
}

/// The number of lines drawn in the row `name`.
fn lines(shapes: &[Shape], name: &str) -> usize {
    let at = label(shapes, name);
    let (rect, _) = *(row_frames(shapes).iter())
        .find(|(rect, _)| rect.contains(at))
        .unwrap();
    let inside = |shape: &&Shape| matches!(shape, Shape::LineSegment { points, .. } if points.iter().all(|p| rect.contains(*p)));
    shapes.iter().filter(inside).count()
}

#[test]
fn it_is_an_empty_frame_whose_click_asks_to_make_it_and_then_a_wave_to_preview() {
    let mut pane = Pane::new();
    pane.buffers.retain(|(name, _)| name != DRY);
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(None, vec![]);
    assert_eq!(lines(&shapes, DRY), 0);
    let at = below(label(&shapes, DRY));
    let asked = |browse: Option<&str>, preview: Option<&str>| Asked {
        browse: browse.map(str::to_owned),
        preview: preview.map(str::to_owned),
    };
    assert_eq!(
        pane.click_asks(at, PointerButton::Primary),
        asked(Some("dry"), None)
    );
    assert_eq!(
        pane.click_asks(at, PointerButton::Secondary),
        asked(None, None)
    );

    pane.buffers.push((DRY.to_owned(), Arc::new(wav(2000))));
    let (shapes, _) = pane.draw(None, vec![]);
    assert!(lines(&shapes, DRY) > 0);
    // Without the lines between the slices, which are the render's.
    assert_eq!(lines(&shapes, "drum.wav"), lines(&shapes, DRY) + 4);
    assert_eq!(
        pane.click_asks(at, PointerButton::Primary),
        asked(None, Some(DRY))
    );
}

#[test]
fn it_has_no_place_before_the_drums_are_rendered() {
    let mut pane = Pane::new();
    pane.buffers.retain(|(name, _)| name == "drum.mid");
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw(None, vec![]);
    assert!(labels(&shapes).iter().all(|(text, _)| text != DRY));
}

#[test]
fn while_it_alone_is_made_the_other_rows_keep_their_contents_and_a_click_asks_nothing() {
    let mut pane = Pane::new();
    pane.buffers.retain(|(name, _)| name != DRY);
    pane.draw(None, vec![]);
    let (shapes, _) = pane.draw_making(None, Some(&[]), vec![]);
    assert_eq!(lines(&shapes, DRY), 0);
    assert!(lines(&shapes, "drum.wav") > 0 && lines(&shapes, "result.wav") > 0);
    let at = below(label(&shapes, DRY));
    for pressed in [true, false] {
        let event = egui::Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let events = vec![egui::Event::PointerMoved(at), event];
        assert_eq!(
            pane.draw_making(None, Some(&[]), events).1,
            Asked::default()
        );
    }
}
