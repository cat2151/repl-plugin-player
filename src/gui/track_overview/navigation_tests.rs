//! The mouse on the Track Overview pane's zoom bars, minimap and rows, read back from what
//! the pane draws (see [`super::pane`]).
use super::pane::{
    END, FIRST, Pane, TRACKS, bars, beat_at, beats, minimap, near, rows, strokes, viewport, x_of,
};
use eframe::egui::{self, PointerButton, Rect, Shape, vec2};

#[test]
fn the_zoom_bars_zoom_by_click_right_click_wheel_and_drag() {
    let mut pane = Pane::new(vec2(800.0, 400.0));
    let shapes = pane.settle();
    let (_, scale) = beats(&shapes);
    assert_eq!(scale, 96.0);
    let (top, left) = bars(&shapes);
    let view = viewport(&shapes);

    // A click zooms time in by 1.5 and brings the clicked beat to the middle.
    // (Far enough from the start that the scroll need not stop at 0 to do so.)
    let at = egui::pos2(view.left() + 500.0, top.center().y);
    let clicked = beat_at(&shapes, at.x);
    let shapes = pane.click(at, PointerButton::Primary);
    assert_eq!(beats(&shapes).1, 96.0 * 1.5);
    let x = x_of(&shapes, clicked);
    assert!(near(x, view.center().x), "{clicked} {x} {view:?}");
    // A right click zooms out by as much.
    let shapes = pane.click(at, PointerButton::Secondary);
    assert!(near(beats(&shapes).1, 96.0));

    // The wheel zooms around the pointer, whose beat stays under it.
    let at = egui::pos2(view.left() + 150.0, top.center().y);
    let under = beat_at(&shapes, at.x);
    let shapes = pane.wheel(at, vec2(0.0, 40.0));
    let zoomed = beats(&shapes).1;
    assert!(zoomed > 96.0 * 1.3 && zoomed < 96.0 * 1.6, "{zoomed}");
    assert!(near(x_of(&shapes, under), at.x), "{under}");

    // A drag makes the dragged span fill nine tenths of the view, centered.
    let (from, to) = (view.left() + 100.0, view.left() + 300.0);
    let span = (beat_at(&shapes, from), beat_at(&shapes, to));
    let shapes = pane.drag(
        egui::pos2(from, top.center().y),
        egui::pos2(to, top.center().y),
    );
    let filled = x_of(&shapes, span.1) - x_of(&shapes, span.0);
    assert!(near(filled, view.width() * 0.9), "{filled} {view:?}");
    let middle = x_of(&shapes, (span.0 + span.1) / 2.0);
    assert!(near(middle, view.center().x), "{middle} {span:?} {view:?}");

    // The left bar zooms the rows the same ways.
    let row = rows(&shapes)[0].height();
    assert_eq!(row, 60.0);
    let at = egui::pos2(left.center().x, view.top() + 30.0);
    let shapes = pane.click(at, PointerButton::Primary);
    assert!(near(rows(&shapes)[0].height(), 90.0));
    let shapes = pane.click(at, PointerButton::Secondary);
    assert!(near(rows(&shapes)[0].height(), 60.0));
    // The wheel keeps the row under the pointer there.
    let at = egui::pos2(left.center().x, view.top() + 100.0);
    let under = rows(&shapes)
        .iter()
        .position(|r| r.y_range().contains(at.y))
        .unwrap();
    let offset = at.y - rows(&shapes)[under].top();
    let shapes = pane.wheel(at, vec2(0.0, 40.0));
    let grown = rows(&shapes)[under];
    assert!(grown.height() > 60.0 * 1.3, "{grown:?}");
    let ratio = grown.height() / 60.0;
    assert!(near(grown.top() + offset * ratio, at.y), "{grown:?}");
}

#[test]
fn zooming_out_fits_the_whole_song_and_stops() {
    let mut pane = Pane::new(vec2(800.0, 400.0));
    let shapes = pane.settle();
    let (top, left) = bars(&shapes);
    let view = viewport(&shapes);
    let first = rows(&shapes)[0].top();
    for _ in 0..12 {
        pane.click(top.center(), PointerButton::Secondary);
        pane.click(left.center(), PointerButton::Secondary);
    }
    let shapes = pane.settle();
    // The song and the beat after it fill the view's width.
    let (origin, scale) = beats(&shapes);
    assert!(near(origin, view.left()), "{origin} {view:?}");
    assert!(near(scale * (END as f32 + 1.0), view.width()), "{scale}");
    // Every row is in the view: it starts at the top and the wheel has nothing to scroll.
    let all = rows(&shapes);
    assert_eq!(all.len(), TRACKS);
    let height = all[0].height();
    assert!(height < 60.0 && near(all[0].top(), first), "{all:?}");
    let shapes = pane.wheel(view.center(), vec2(0.0, -200.0));
    assert_eq!(rows(&shapes), all);
    // And zooming out further changes nothing.
    pane.click(left.center(), PointerButton::Secondary);
    let shapes = pane.click(top.center(), PointerButton::Secondary);
    assert_eq!(rows(&shapes)[0].height(), height);
    assert!(near(beats(&shapes).1, scale));
    // The minimap's frame spans the whole minimap.
    let (ground, shown) = minimap(&shapes);
    assert!(near(shown.left(), ground.left()) && shown.right() >= ground.right() - 0.5);
}

#[test]
fn the_minimap_frames_the_view_and_moves_it_by_drag_and_click() {
    let mut pane = Pane::new(vec2(800.0, 400.0));
    let shapes = pane.settle();
    let view = viewport(&shapes);
    let (ground, shown) = minimap(&shapes);
    let to_minimap = |beat: f32| ground.left() + beat / END as f32 * ground.width();
    // The frame spans the beats the view shows.
    let check = |shapes: &[Shape], shown: Rect| {
        let first = beat_at(shapes, view.left());
        let last = beat_at(shapes, view.right());
        assert!(near(shown.left(), to_minimap(first)), "{first} {shown:?}");
        assert!(near(shown.right(), to_minimap(last)), "{last} {shown:?}");
    };
    check(&shapes, shown);
    assert!(near(beat_at(&shapes, view.left()), 0.0));

    // A drag from inside the frame moves it, and the view, as far as the pointer went.
    let from = shown.center();
    let shapes = pane.drag(from, from + vec2(60.0, 0.0));
    let (_, moved) = minimap(&shapes);
    assert!(
        near(moved.left(), shown.left() + 60.0),
        "{moved:?} {shown:?}"
    );
    check(&shapes, moved);
    let rows_before = rows(&shapes);

    // A click outside the frame centers the view on the clicked beat; rows do not move.
    let at = egui::pos2(ground.left() + ground.width() * 0.75, ground.center().y);
    let shapes = pane.click(at, PointerButton::Primary);
    let (_, centered) = minimap(&shapes);
    check(&shapes, centered);
    assert!(near(centered.center().x, at.x), "{centered:?} {at:?}");
    assert_eq!(rows(&shapes), rows_before);
}

#[test]
fn two_panes_keep_their_own_zoom_and_place() {
    let mut pane = Pane::new(vec2(1600.0, 400.0));
    pane.two = true;
    let shapes = pane.settle();
    let both = |shapes: &[Shape]| -> Vec<f32> {
        (strokes(shapes, FIRST.gamma_multiply(0.8)).iter())
            .map(|frame| frame.width() / END as f32)
            .collect()
    };
    assert_eq!(both(&shapes), [96.0, 96.0]);
    let (top, _) = bars(&shapes);
    let shapes = pane.click(top.center(), PointerButton::Primary);
    assert_eq!(both(&shapes), [144.0, 96.0]);
}

#[test]
fn a_shorter_song_and_fewer_tracks_leave_no_view_past_them() {
    let mut pane = Pane::new(vec2(800.0, 400.0));
    let shapes = pane.settle();
    let (top, left) = bars(&shapes);
    let view = viewport(&shapes);
    for _ in 0..3 {
        pane.click(top.center(), PointerButton::Primary);
    }
    pane.click(left.center(), PointerButton::Primary);
    // Scrolled to the song's end and the last track.
    let (ground, _) = minimap(&pane.settle());
    pane.click(
        ground.right_center() - vec2(1.0, 0.0),
        PointerButton::Primary,
    );
    let shapes = pane.wheel(view.center(), vec2(0.0, -2000.0));
    // Only the rows in the view are drawn: the last ones.
    let scrolled = rows(&shapes);
    let named = |shapes: &[Shape], label: &str| {
        (shapes.iter()).any(|s| matches!(s, Shape::Text(t) if t.galley.text() == label))
    };
    assert!(scrolled.len() < TRACKS, "{scrolled:?}");
    assert!(named(&shapes, &(TRACKS - 1).to_string()) && !named(&shapes, "0"));

    // Two tracks of eight beats: the song's end and both rows are in the view.
    let end = 8.0;
    pane.tracks.truncate(2);
    for track in &mut pane.tracks {
        let clip = &mut track.clips[0];
        clip.end = end;
        clip.notes.retain(|note| note.end <= end);
    }
    pane.end = end;
    let shapes = pane.settle();
    let frame = strokes(&shapes, FIRST.gamma_multiply(0.8))[0];
    let scale = frame.width() / end as f32;
    assert!(near(scale, 96.0 * 1.5f32.powi(3)), "{scale}");
    // The beat after the end closes the view, as the scroll can go no further.
    assert!(
        near(frame.right() + scale, view.right()),
        "{frame:?} {view:?}"
    );
    let shown = rows(&shapes);
    assert_eq!(shown.len(), 2);
    assert!(near(shown[0].top(), view.top() - 2.0), "{shown:?} {view:?}");
}

#[test]
fn tiny_panes_do_not_panic() {
    for size in [
        vec2(0.0, 0.0),
        vec2(3.0, 300.0),
        vec2(300.0, 3.0),
        vec2(300.0, 50.0),
    ] {
        let mut pane = Pane::new(size);
        pane.settle();
        for at in [
            egui::pos2(1.0, 1.0),
            egui::pos2(20.0, 30.0),
            egui::pos2(150.0, 20.0),
        ] {
            pane.click(at, PointerButton::Primary);
            pane.click(at, PointerButton::Secondary);
            pane.wheel(at, vec2(0.0, -400.0));
            pane.drag(at, at + vec2(40.0, 10.0));
        }
    }
}
