//! Rows a script listed with the names of their sounds: the label column fits them, a name
//! too long for it is cut and shown whole on hover, and the row sets are off.
use super::*;

const LONG: &str = "38 a sample name too long for the widest label column there is";

fn named() -> Grid {
    let mut grid = grid();
    grid.rows[0].label = "42 closed_hat_d0".into();
    grid.rows[1].label = LONG.into();
    grid.tonic = None;
    grid
}

fn elided(shapes: &[Shape], needle: &str) -> bool {
    let found = shapes.iter().find_map(|shape| match shape {
        Shape::Text(text) if text.galley.text() == needle => Some(text.galley.elided),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{needle} is not drawn"))
}

#[test]
fn a_name_fits_the_label_column_or_is_cut_and_shown_whole_on_hover() {
    let ctx = context();
    let mut pane = Pane::new(named());
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    assert!(!elided(&shapes, "42 closed_hat_d0"));
    assert!(elided(&shapes, LONG));
    let first_cell = text_rect(&shapes, "1").unwrap().center().x - CELL.x / 2.0;
    for name in ["42 closed_hat_d0", LONG] {
        let rect = text_rect(&shapes, name).unwrap();
        assert!(rect.right() < first_cell, "{name}: {rect:?}");
    }

    let mut hovered = |name: &str| {
        let at = text_rect(&shapes, name).unwrap().center();
        pane.step(&ctx, vec![Event::PointerMoved(at)]);
        pane.step(&ctx, vec![]);
        let shown = texts(&pane.step(&ctx, vec![]));
        pane.step(&ctx, vec![Event::PointerGone]);
        shown.iter().filter(|text| *text == name).count()
    };
    assert_eq!(hovered(LONG), 2);
    assert_eq!(hovered("42 closed_hat_d0"), 1);
}

#[test]
fn a_click_past_the_wider_labels_hits_the_cell_under_it() {
    let ctx = context();
    let mut pane = Pane::new(named());
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    let column = text_rect(&shapes, "1").unwrap().center().x;
    let name = text_rect(&shapes, "42 closed_hat_d0").unwrap().center();
    for (x, expected) in [
        (column, Action::Click { pitch: 72, step: 0 }),
        (name.x, Action::Listen(72)),
    ] {
        let at = Pos2::new(x, name.y);
        pane.step(&ctx, vec![Event::PointerMoved(at)]);
        pane.step(&ctx, vec![press(at, PointerButton::Primary, true)]);
        pane.step(&ctx, vec![press(at, PointerButton::Primary, false)]);
        assert_eq!(pane.actions(), [expected]);
    }
}

#[test]
fn the_row_sets_are_off_while_the_rows_are_listed() {
    for (rows, expected) in [
        (Some(RowSet::Chord), vec![Action::Rows(RowSet::Scale)]),
        (None, vec![]),
    ] {
        let ctx = context();
        let mut pane = Pane::new(named());
        pane.rows = rows;
        pane.draw(&ctx);
        let at = text_rect(&pane.draw(&ctx), "Scale").unwrap().center();
        pane.step(&ctx, vec![Event::PointerMoved(at)]);
        pane.step(&ctx, vec![press(at, PointerButton::Primary, true)]);
        pane.step(&ctx, vec![press(at, PointerButton::Primary, false)]);
        assert_eq!(pane.actions(), expected, "{rows:?}");
    }
}

#[test]
fn the_cursor_stays_in_view_when_a_longer_list_takes_the_place_of_the_rows() {
    let ctx = context();
    let mut pane = Pane::new(named());
    pane.rows = None;
    pane.draw(&ctx);
    pane.draw(&ctx);
    let above = (64..=127).rev().map(|pitch| row(pitch, &[], &[], &[]));
    let mut grid = named();
    grid.rows.retain(|row| row.pitch < 64);
    grid.rows.splice(0..0, above);
    grid.spread = None;
    pane.grid = Some(grid);
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    // The cursor is on D4's row.
    assert!(text_rect(&shapes, "D4").is_some());
    assert!(text_rect(&shapes, "G9").is_none());
}
