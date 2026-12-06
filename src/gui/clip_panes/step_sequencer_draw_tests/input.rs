//! The mouse on `builtin/step-sequencer`: clicks, drags on the grid and the zoom bar.
use super::*;

/// Presses at `from`, moves through `through` one frame each, and releases at the last;
/// returns the drag in progress after each move.
fn drag(
    pane: &mut Pane,
    ctx: &egui::Context,
    button: PointerButton,
    from: Pos2,
    through: &[Pos2],
) -> Vec<Option<Gesture>> {
    pane.step(ctx, vec![Event::PointerMoved(from)]);
    pane.step(ctx, vec![press(from, button, true)]);
    let mut during = vec![];
    for &at in through {
        pane.step(ctx, vec![Event::PointerMoved(at)]);
        let gesture = pane.gesture.take();
        during.push(gesture.clone());
        pane.gesture.set(gesture);
    }
    let last = *through.last().unwrap_or(&from);
    pane.step(ctx, vec![press(last, button, false)]);
    pane.step(ctx, vec![]);
    during
}

fn click(pane: &mut Pane, ctx: &egui::Context, at: Pos2, button: PointerButton) {
    drag(pane, ctx, button, at, &[]);
}

#[test]
fn s60_s20_a_cell_click_toggles_there_and_a_label_click_listens() {
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.draw(&ctx);
    let at = origin(&pane.draw(&ctx));
    click(
        &mut pane,
        &ctx,
        cell(at, 4, 6, CELL.y),
        PointerButton::Primary,
    );
    assert_eq!(pane.actions(), [Action::Click { pitch: 62, step: 6 }]);
    let label = at + vec2(10.0, HEADER + 1.5 * CELL.y);
    click(&mut pane, &ctx, label, PointerButton::Primary);
    assert_eq!(pane.actions(), [Action::Listen(70)]);
}

#[test]
fn s4b_toolbar_buttons_and_wheels_send_their_actions() {
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    let center = |item: &str| text_rect(&shapes, item).unwrap().center();
    for (item, action) in [
        ("◀", Action::Page { next: false }),
        ("▶", Action::Page { next: true }),
        ("Loop", Action::Loop),
        ("Scale", Action::Rows(RowSet::Scale)),
    ] {
        click(&mut pane, &ctx, center(item), PointerButton::Primary);
        assert_eq!(pane.actions(), [action], "{item}");
    }
    // Without a clip there, ◀ and ▶ are off.
    pane.pages = false;
    for item in ["◀", "▶"] {
        click(&mut pane, &ctx, center(item), PointerButton::Primary);
        assert_eq!(pane.actions(), [], "{item}");
    }
    // Solo chooses what a loop sounds, so it waits for Loop.
    click(&mut pane, &ctx, center("Solo"), PointerButton::Primary);
    assert_eq!(pane.actions(), []);
    pane.looping = true;
    click(&mut pane, &ctx, center("Solo"), PointerButton::Primary);
    assert_eq!(pane.actions(), [Action::Solo]);
    for (item, end) in [("meas. 2", false), ("meas. 3", true)] {
        for (delta, wheel) in [(1, 40.0), (-1, -40.0)] {
            let at = center(item);
            pane.step(&ctx, vec![Event::PointerMoved(at)]);
            let turn = Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, wheel),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            };
            pane.step(&ctx, vec![turn]);
            assert_eq!(pane.actions(), [Action::Boundary { end, delta }], "{item}");
            // A wheel turn is one measure however long egui smooths it.
            pane.step(&ctx, vec![]);
            assert_eq!(pane.actions(), [], "{item}");
        }
    }
}

#[test]
fn s61_s62_s65_s67_a_drag_from_an_empty_cell_draws_until_it_is_released() {
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.draw(&ctx);
    let at = origin(&pane.draw(&ctx));
    let through = [cell(at, 4, 7, CELL.y), cell(at, 5, 9, CELL.y)];
    let during = drag(
        &mut pane,
        &ctx,
        PointerButton::Primary,
        cell(at, 4, 6, CELL.y),
        &through,
    );
    // The drag shows itself (the app draws it and puts the cursor on its last cell) but
    // makes no edit until the release, which makes one.
    assert_eq!(
        during.last().unwrap(),
        &Some(Gesture::Draw(vec![(62, 6), (62, 7), (60, 9)]))
    );
    let points = vec![(62, 6), (62, 7), (60, 9)];
    assert_eq!(pane.actions(), [Action::Gesture(Gesture::Draw(points))]);
    assert_eq!(pane.gesture.take(), None);
    // S65: the grid, wider than the pane, did not scroll with the drag.
    assert_eq!(origin(&pane.draw(&ctx)), at);
}

/// Fast input can deliver a whole drag, press to release, within one frame.
#[test]
fn s68_a_drag_pressed_and_released_within_one_frame_still_draws_and_resizes() {
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.draw(&ctx);
    let at = origin(&pane.draw(&ctx));
    let (from, to) = (cell(at, 5, 6, CELL.y), cell(at, 4, 9, CELL.y));
    pane.step(&ctx, vec![Event::PointerMoved(from)]);
    let whole = |from, to| {
        vec![
            press(from, PointerButton::Primary, true),
            Event::PointerMoved(to),
            press(to, PointerButton::Primary, false),
        ]
    };
    pane.step(&ctx, whole(from, to));
    pane.step(&ctx, vec![]);
    let draw = Gesture::Draw(vec![(60, 6), (62, 9)]);
    assert_eq!(pane.actions(), [Action::Gesture(draw)]);
    assert_eq!(pane.gesture.take(), None);

    let end = cell(at, 3, 2, CELL.y) + vec2(CELL.x / 2.0 - 3.0, 0.0);
    pane.step(&ctx, vec![Event::PointerMoved(end)]);
    pane.step(&ctx, whole(end, cell(at, 3, 5, CELL.y)));
    pane.step(&ctx, vec![]);
    let resize = Gesture::Resize {
        pitch: 64,
        step: 2,
        to: 5,
    };
    assert_eq!(pane.actions(), [Action::Gesture(resize)]);
}

#[test]
fn s63_s64_a_drag_from_a_notes_end_resizes_it_and_from_its_middle_does_nothing() {
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.draw(&ctx);
    let at = origin(&pane.draw(&ctx));
    let end = cell(at, 3, 2, CELL.y) + vec2(CELL.x / 2.0 - 3.0, 0.0);
    let (_, platform) = pane.run(&ctx, 5.0, vec![Event::PointerMoved(end)]);
    assert_eq!(platform.cursor_icon, egui::CursorIcon::ResizeHorizontal);
    let middle = Event::PointerMoved(cell(at, 3, 1, CELL.y));
    let (_, platform) = pane.run(&ctx, 5.1, vec![middle]);
    assert_eq!(platform.cursor_icon, egui::CursorIcon::Default);

    let through = [cell(at, 3, 4, CELL.y), cell(at, 3, 5, CELL.y)];
    let during = drag(&mut pane, &ctx, PointerButton::Primary, end, &through);
    let resize = |to| Gesture::Resize {
        pitch: 64,
        step: 2,
        to,
    };
    assert_eq!(during, [Some(resize(4)), Some(resize(5))]);
    assert_eq!(pane.actions(), [Action::Gesture(resize(5))]);

    let middle = cell(at, 3, 1, CELL.y);
    let during = drag(&mut pane, &ctx, PointerButton::Primary, middle, &through);
    assert_eq!(during, [None, None]);
    assert_eq!(pane.actions(), []);
}

/// The zoom bar's rect, drawn 2 px inside it while not hovered.
fn bar(shapes: &[Shape]) -> Rect {
    fills(shapes, Color32::from_gray(75))[0].expand(2.0)
}

fn zoomed(pane: &Pane) -> f32 {
    match pane.actions()[..] {
        [Action::Zoom(zoom)] => zoom,
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn s70_s71_the_zoom_bar_zooms_by_click_wheel_and_span_within_its_limits() {
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    let zone = bar(&shapes);
    assert!(texts(&shapes).iter().any(|t| t == "zoom"));
    click(&mut pane, &ctx, zone.center(), PointerButton::Primary);
    assert_eq!(zoomed(&pane), 1.5);
    click(&mut pane, &ctx, zone.center(), PointerButton::Secondary);
    assert_eq!(zoomed(&pane), 1.0 / 1.5);
    // The view's height holds one row at most, and the rows are half height at least.
    pane.zoom = 100.0;
    click(&mut pane, &ctx, zone.center(), PointerButton::Primary);
    assert_eq!(zoomed(&pane), zone.height() / CELL.y);
    pane.zoom = 0.5;
    click(&mut pane, &ctx, zone.center(), PointerButton::Secondary);
    assert_eq!(zoomed(&pane), 0.5);
    pane.zoom = 1.0;
    let turn = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, 30.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    };
    pane.step(&ctx, vec![Event::PointerMoved(zone.center())]);
    pane.step(&ctx, vec![turn]);
    // egui spreads the turn over frames; each zooms in from the app's zoom.
    for _ in 0..20 {
        pane.step(&ctx, vec![]);
    }
    let wheel = pane.actions();
    assert!(!wheel.is_empty());
    for zoom in wheel {
        assert!(matches!(zoom, Action::Zoom(z) if z > 1.0 && z <= 0.3f32.exp() + 1e-4));
    }
    // A drag over 40 px makes them fill the view; one of 2 px or less is no span but a click.
    let top = zone.top() + 20.0;
    let span = [
        Pos2::new(zone.center().x, top + 20.0),
        Pos2::new(zone.center().x, top + 40.0),
    ];
    drag(
        &mut pane,
        &ctx,
        PointerButton::Primary,
        Pos2::new(zone.center().x, top),
        &span,
    );
    assert!((zoomed(&pane) - zone.height() / 40.0).abs() < 1e-4);
    let short = [Pos2::new(zone.center().x, top + 1.0)];
    drag(
        &mut pane,
        &ctx,
        PointerButton::Primary,
        Pos2::new(zone.center().x, top),
        &short,
    );
    assert_eq!(pane.actions(), [Action::Zoom(1.5)]);
    // The header keeps its height as the rows grow.
    let before = origin(&pane.draw(&ctx));
    pane.zoom = 2.0;
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    let after = origin(&shapes);
    assert_eq!(after.y, before.y);
    let c5 = text_rect(&shapes, "C5").unwrap().center().y;
    let a_sharp = text_rect(&shapes, "A#4").unwrap().center().y;
    assert!(near(a_sharp - c5, 2.0 * CELL.y));
}

/// Sixty rows with notes on rows 40 to 42, far below the 300 px view.
#[test]
fn s49_opening_centers_the_rows_of_the_notes() {
    let mut grid = grid();
    grid.rows = (0..60)
        .map(|i| {
            let pitch = 100 - i as u8;
            let note = (40..=42).contains(&i);
            let cells: &[(usize, Kind)] = if note {
                &[(0, Kind::Head { aligned: true })]
            } else {
                &[]
            };
            row(pitch, cells, &[], &[])
        })
        .collect();
    grid.cursor = (100, 0);
    grid.spread = Some((40, 42));
    let ctx = context();
    let mut pane = Pane::new(grid);
    for _ in 0..3 {
        pane.draw(&ctx);
    }
    let shapes = pane.draw(&ctx);
    // Rows out of the view are not drawn; the notes are, near the middle of the grid's view.
    let notes = fills(&shapes, NOTE);
    assert_eq!(notes.len(), 3, "{notes:?}");
    // S4C: the top row (E7), scrolled far out of the view, has no label.
    assert!(text_rect(&shapes, "E7").is_none());
    assert!(text_rect(&shapes, "C4").is_some());
    let zone = bar(&shapes);
    let middle = (notes[0].center().y + notes[2].center().y) / 2.0;
    assert!(
        (middle - zone.center().y).abs() < CELL.y,
        "{middle} {zone:?}"
    );
}
