//! The toolbar of `builtin/step-sequencer` as drawn: its items, hovers and the error.
use super::*;

#[test]
fn s4b_s4a_toolbar_with_key_hovers_and_the_error_below() {
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.error = Some("Measure 5 is outside the clip");
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    let texts = texts(&shapes);
    for item in [
        "Track 0",
        "◀",
        "2",
        "▶",
        "A",
        "meas. 2",
        "B",
        "meas. 3",
        "Loop",
        "Solo",
        "Chromatic",
        "Scale",
        "Penta",
        "Chord",
    ] {
        assert!(texts.iter().any(|t| t == item), "{item} in {texts:?}");
    }
    let error = shapes.iter().find_map(|shape| match shape {
        Shape::Text(text) if text.galley.text() == "Measure 5 is outside the clip" => {
            Some((text.pos.y, text.galley.job.sections[0].format.color))
        }
        _ => None,
    });
    let (y, color) = error.expect("the error is drawn");
    assert_eq!(color, Color32::LIGHT_RED);
    // Below the grid's six rows.
    assert!(y >= origin(&shapes).y + HEADER + 6.0 * CELL.y, "{y}");

    // Solo answers only while it is enabled, with Loop on.
    pane.looping = true;
    for (item, hint) in [
        ("◀", "PageUp"),
        ("▶", "PageDown"),
        ("meas. 2", "[ / ]"),
        ("meas. 3", "Shift+[ / Shift+]"),
        ("Loop", "R"),
        ("Solo", "S"),
        ("Penta", "/"),
    ] {
        let at = text_rect(&shapes, item).unwrap().center();
        pane.step(&ctx, vec![Event::PointerMoved(at)]);
        let tips = self::texts(&pane.step(&ctx, vec![]));
        assert!(tips.iter().any(|t| t == hint), "{item}: {hint} in {tips:?}");
        pane.step(&ctx, vec![Event::PointerGone]);
    }
}
