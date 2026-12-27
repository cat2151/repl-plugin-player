//! What the Track Overview pane tells the app of clicks, and how it shows the transport: the
//! playhead's line, the loop in the A-B repeat row, and the view that follows the playhead.
use super::pane::{MINIMAP, Pane, bars, beat_at, minimap, near, rows, viewport, x_of};
use eframe::egui::{Color32, PointerButton, Rect, Shape, pos2, vec2};
use repl_extension_api::{clips::Signature, tracks::Click};

const PLAYHEAD: Color32 = Color32::from_rgb(0xfd, 0x97, 0x1f);

/// A pane that shows the whole song: the top bar zoomed out three times.
fn whole_song() -> (Pane, Vec<Shape>) {
    let mut pane = Pane::new(vec2(1200.0, 500.0));
    let shapes = pane.settle();
    let (top, _) = bars(&shapes);
    for _ in 0..3 {
        pane.click(top.center(), PointerButton::Secondary);
    }
    let shapes = pane.settle();
    (pane, shapes)
}

/// The x of each playhead line drawn over `rect`.
fn playheads(shapes: &[Shape], rect: Rect) -> Vec<f32> {
    (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::LineSegment { points, stroke }
                if stroke.color == PLAYHEAD && rect.contains(points[0].lerp(points[1], 0.5)) =>
            {
                Some(points[0].x)
            }
            _ => None,
        })
        .collect()
}

/// The playhead's line over the rows: from the first row's top down.
#[track_caller]
fn lane_playhead(shapes: &[Shape]) -> Option<f32> {
    let view = viewport(shapes);
    let below = Rect::from_x_y_ranges(view.x_range(), view.top() - 4.0..=f32::INFINITY);
    match playheads(shapes, below)[..] {
        [] => None,
        [x] => Some(x),
        ref many => panic!("{many:?}"),
    }
}

#[test]
fn a_click_in_a_row_tells_the_track_and_the_start_of_its_measure() {
    let (mut pane, shapes) = whole_song();
    let row = rows(&shapes)[1];
    let y = row.center().y;
    // 4/4: the middle of measure 5 is beat 17.5.
    pane.click(pos2(x_of(&shapes, 17.5), y), PointerButton::Primary);
    let told = pane.clicks.take();
    assert_eq!(
        told,
        [Click::Measure {
            track: 1,
            beat: 16.0
        }]
    );

    // 4/4, then 3/4 from beat 8: measures start at 0, 4, 8, 11, 14, 17 and 20.
    let signature = |start, numerator| Signature {
        start,
        numerator,
        denominator: 4,
    };
    pane.signatures = vec![signature(0.0, 4), signature(8.0, 3)];
    let shapes = pane.settle();
    let first = rows(&shapes)[0].center().y;
    pane.click(pos2(x_of(&shapes, 17.5), first), PointerButton::Primary);
    pane.click(pos2(x_of(&shapes, 13.9), y), PointerButton::Primary);
    let told = pane.clicks.take();
    let expected = [
        Click::Measure {
            track: 0,
            beat: 17.0,
        },
        Click::Measure {
            track: 1,
            beat: 11.0,
        },
    ];
    assert_eq!(told, expected);
}

#[test]
fn names_the_repeat_row_and_past_the_end_tell_nothing() {
    let (mut pane, shapes) = whole_song();
    let row = rows(&shapes)[0];
    let view = viewport(&shapes);
    // The name column, the A-B repeat row above the rows, and the beat after the song.
    pane.click(
        pos2(row.left() + 20.0, row.center().y),
        PointerButton::Primary,
    );
    pane.click(
        pos2(view.center().x, view.top() - 12.0),
        PointerButton::Primary,
    );
    let past = x_of(&shapes, 32.5);
    assert!(past < view.right(), "{past} {view:?}");
    pane.click(pos2(past, row.center().y), PointerButton::Primary);
    // A drag on the minimap moves the view only.
    let (ground, _) = minimap(&shapes);
    pane.drag(ground.center(), ground.center() + vec2(40.0, 0.0));
    assert_eq!(pane.clicks.take(), []);
}

#[test]
fn a_click_on_the_minimap_tells_its_beat() {
    let mut pane = Pane::new(vec2(1200.0, 500.0));
    let shapes = pane.settle();
    let (ground, _) = minimap(&shapes);
    let at = pos2(ground.left() + ground.width() * 0.75, ground.center().y);
    pane.click(at, PointerButton::Primary);
    match pane.clicks.take()[..] {
        [Click::Minimap { beat }] => assert!((beat - 24.0).abs() < 0.1, "{beat}"),
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn the_playhead_and_the_loop_are_drawn_where_their_beats_are() {
    let (mut pane, _) = whole_song();
    pane.playhead = 6.0;
    pane.repeat = Some((4.0, 12.0));
    let shapes = pane.settle();
    let at = lane_playhead(&shapes).expect("No playhead over the rows");
    assert!(near(at, x_of(&shapes, 6.0)), "{at}");
    let (ground, _) = minimap(&shapes);
    let mapped = ground.left() + ground.width() * 6.0 / 32.0;
    let on_map = playheads(&shapes, ground);
    assert!(on_map.len() == 1 && near(on_map[0], mapped), "{on_map:?}");

    // The loop's span in the row above the rows, with its ends marked A and B.
    let view = viewport(&shapes);
    let spans: Vec<Rect> = (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.fill == MINIMAP.gamma_multiply(0.3) => Some(rect.rect),
            _ => None,
        })
        .collect();
    let [span] = spans[..] else {
        panic!("{spans:?}")
    };
    assert!(span.bottom() <= view.top(), "{span:?} {view:?}");
    assert!(near(span.left(), x_of(&shapes, 4.0)), "{span:?}");
    assert!(near(span.right(), x_of(&shapes, 12.0)), "{span:?}");
    for label in ["A", "B"] {
        let found = shapes.iter().any(|shape| match shape {
            Shape::Text(text) => text.galley.text() == label,
            _ => false,
        });
        assert!(found, "{label}");
    }
}

/// Plays on by `beats` a frame, `frames` times, and gives the playhead's x last drawn.
#[track_caller]
fn play_on(pane: &mut Pane, frames: usize, beats: f64) -> (f32, Vec<Shape>) {
    let mut shapes = vec![];
    for _ in 0..frames {
        pane.playhead += beats;
        shapes = pane.step(vec![]);
    }
    let x = lane_playhead(&shapes).expect("No playhead over the rows");
    (x, shapes)
}

#[test]
fn playing_keeps_the_playhead_in_the_middle_until_moved_by_hand() {
    let mut pane = Pane::new(vec2(1000.0, 500.0));
    let shapes = pane.settle();
    let view = viewport(&shapes);
    let middle = view.center().x;
    pane.playing = true;
    // From the start the view stays until the playhead reaches its middle, then follows.
    let (x, _) = play_on(&mut pane, 4, 0.5);
    assert!(near(x, view.left() + 2.0 * 96.0), "{x}");
    let (x, shapes) = play_on(&mut pane, 20, 0.5);
    assert!(near(x, middle), "{x} {middle}");
    assert!(near(beat_at(&shapes, x), 12.0), "{}", beat_at(&shapes, x));

    // The wheel moves time by hand: the view stays as the playhead goes on.
    let lanes = rows(&shapes)[1].center().y;
    pane.wheel(pos2(middle, lanes), vec2(-100.0, 0.0));
    let (x, _) = play_on(&mut pane, 2, 0.5);
    let (later, _) = play_on(&mut pane, 2, 0.5);
    assert!(near(later - x, 96.0), "{x} {later}");

    // A click in a row follows again.
    let at = pos2(view.left() + 200.0, lanes);
    pane.click(at, PointerButton::Primary);
    let (x, _) = play_on(&mut pane, 1, 0.5);
    assert!(near(x, middle), "{x} {middle}");

    // The minimap's drag stops it; playing again follows again.
    let (ground, shown) = minimap(&pane.settle());
    pane.drag(shown.center(), shown.center() - vec2(30.0, 0.0));
    let (x, _) = play_on(&mut pane, 1, 0.5);
    assert!(!near(x, middle), "{x} {middle} {ground:?}");
    pane.playing = false;
    pane.settle();
    pane.playing = true;
    let (x, _) = play_on(&mut pane, 1, 0.5);
    assert!(near(x, middle), "{x} {middle}");

    // So does a zoom of time, and a drag on the scroll bar at the bottom.
    let (top, left) = bars(&pane.settle());
    pane.click(top.center(), PointerButton::Primary);
    let (x, _) = play_on(&mut pane, 1, 0.5);
    let (later, _) = play_on(&mut pane, 1, 0.5);
    assert!(near(later - x, 0.5 * 144.0), "{x} {later}");
    for moved in [true, false] {
        pane.playing = false;
        pane.settle();
        pane.playing = true;
        let (x, _) = play_on(&mut pane, 1, 0.0);
        assert!(near(x, middle), "{x} {middle}");
        if moved {
            let bar = pos2(middle, left.bottom() - 7.0);
            pane.drag(bar, bar - vec2(80.0, 0.0));
            // The line moves off the middle, or out of the view.
            let x = lane_playhead(&pane.step(vec![]));
            assert!(!x.is_some_and(|x| near(x, middle)), "{x:?} {middle}");
        }
    }
}

#[test]
fn a_stopped_view_does_not_follow() {
    let mut pane = Pane::new(vec2(1000.0, 500.0));
    let shapes = pane.settle();
    let view = viewport(&shapes);
    pane.playhead = 20.0;
    let shapes = pane.settle();
    // Past the view: no line over the rows, and the view is still at the start.
    assert_eq!(lane_playhead(&shapes), None);
    assert!(near(beat_at(&shapes, view.left()), 0.0));
}
