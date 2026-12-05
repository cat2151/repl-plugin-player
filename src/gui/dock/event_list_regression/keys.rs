//! The event list's cursor moved by a click and keys, read from the outline of the drawn row.
use super::super::harness::{Harness, DEFAULT};
use super::playing::numbers;
use eframe::egui::{self, epaint::Shape, Color32, Event, PointerButton, Rect};

/// The color of the cursor's outline and of its mark between rows, as cat-smf-editor's.
const CURSOR: Color32 = Color32::LIGHT_BLUE;

/// Where the cursor is drawn: on a row, or between rows above a row (indices from 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum At {
    Row(usize),
    Gap(usize),
}

/// The rows of `tests/e2e/event-list.js` by index: 0 and 1 are the controls, then a note-on
/// and its note-off for each note. Measure 2 (3/4) has no row; its start is a gap above row 10.
const C4: At = At::Row(2);
const F4_OFF: At = At::Row(9);
const G4: At = At::Row(10);
const A4: At = At::Row(12);
const MEASURE_2: At = At::Gap(10);

/// Each step: keys pressed one after another, then where the cursor must be.
const STEPS: &[(&[&str], At)] = &[
    (&["j"], At::Row(3)),
    (&["ArrowDown"], At::Row(4)),
    (&["k"], At::Row(3)),
    (&["ArrowUp"], C4),
    (&["Home"], At::Row(0)),
    (&["k"], At::Row(0)),
    (&["End"], At::Row(13)),
    (&["j"], At::Row(13)),
    (&["Home", "l"], MEASURE_2),
    (&["l"], G4),
    // Measure 4 starts after the beat of the last event.
    (&["l"], G4),
    (&["h"], MEASURE_2),
    (&["h"], At::Row(0)),
    (&["ArrowRight"], MEASURE_2),
    (&["ArrowRight"], G4),
    (&["ArrowLeft"], MEASURE_2),
    (&["Ctrl+ArrowDown"], G4),
    (&["Ctrl+ArrowDown"], G4),
    (&["Ctrl+ArrowUp"], MEASURE_2),
    (&["Ctrl+ArrowUp"], At::Row(0)),
    (&["Ctrl+ArrowDown"], MEASURE_2),
    (&["j"], G4),
    (&["h", "k"], F4_OFF),
    (&["Home", "Shift+J"], At::Row(4)),
    (&["Shift+J", "Shift+J"], At::Row(8)),
    // The three beats of the 3/4 measure have no row.
    (&["Shift+J"], MEASURE_2),
    (&["Shift+J", "Shift+J"], MEASURE_2),
    (&["Shift+J"], G4),
    (&["Shift+J"], A4),
    (&["Shift+J"], A4),
    (&["Shift+K", "Shift+K"], MEASURE_2),
    (&["Shift+K"], MEASURE_2),
    (&["Shift+K", "Shift+K"], At::Row(8)),
    (&["Home", "PageDown"], G4),
    (&["PageDown"], At::Row(13)),
    (&["PageUp"], At::Row(3)),
    (&["PageUp"], At::Row(0)),
];

/// Clicks a row, switches to Raw mode with `v`, where every event has a numbered row, walks
/// [`STEPS`], then types `j` into the focused editor. Returns the steps checked.
pub(super) fn check(harness: &mut Harness, rows: usize) -> Result<usize, String> {
    // The engine is ready, as `App::ui` finds it after startup.
    harness.editor.startup.update(true, false);
    harness.settle(DEFAULT);
    if let Some(at) = cursor(harness, rows)? {
        return Err(format!("A cursor {at:?} is drawn before any click"));
    }
    let c4 = harness.text("C4").ok_or("C4 is not drawn")?;
    harness.click(c4.center(), PointerButton::Primary);
    press(harness, "v")?;
    let last = numbers(harness).iter().map(|(number, _)| *number).max();
    if last != Some(rows) {
        return Err(format!("Expected {rows} rows in Raw mode"));
    }
    expect(harness, rows, "click on C4 and v", C4)?;
    for (keys, at) in STEPS {
        for key in *keys {
            press(harness, key)?;
        }
        expect(harness, rows, &keys.join(" "), *at)?;
    }
    let before = cursor(harness, rows)?;
    let editor = egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    let typed = |code: &str| code.matches('j').count();
    let was = typed(&harness.editor.code);
    press(harness, "j")?;
    if typed(&harness.editor.code) != was + 1 {
        return Err("j with the editor focused did not reach the editor".into());
    }
    if cursor(harness, rows)? != before {
        return Err("j with the editor focused moved the event list's cursor".into());
    }
    Ok(STEPS.len())
}

fn expect(harness: &Harness, rows: usize, keys: &str, at: At) -> Result<(), String> {
    match cursor(harness, rows)? {
        Some(found) if found == at => Ok(()),
        found => Err(format!("After {keys}: the cursor is {found:?}, not {at:?}")),
    }
}

/// Presses and releases `key` (as `keybinds.toml` names keys); a letter or `Space` also types
/// its text, as a real keyboard does.
pub(in crate::gui::dock) fn press(harness: &mut Harness, key: &str) -> Result<(), String> {
    let event =
        |pressed| crate::keybinds::key_event(key, pressed).ok_or(format!("{key} is no key"));
    let mut down = vec![event(true)?];
    let letter = key.strip_prefix("Shift+").unwrap_or(key);
    if key == "Space" {
        down.push(Event::Text(" ".into()));
    } else if letter.len() == 1 {
        let text = match key.starts_with("Shift+") {
            true => letter.to_uppercase(),
            false => letter.to_lowercase(),
        };
        down.push(Event::Text(text));
    }
    harness.frame(DEFAULT, down);
    harness.frame(DEFAULT, vec![event(false)?]);
    harness.frame(DEFAULT, vec![]);
    Ok(())
}

/// The drawn cursor, found by its outline or its mark between rows and placed by the `Event`
/// column of the rows.
pub(super) fn cursor(harness: &Harness, _rows: usize) -> Result<Option<At>, String> {
    let mut outlines = vec![];
    let mut marks = vec![];
    for shape in harness.shapes() {
        drawn(&shape.shape, &mut outlines, &mut marks);
    }
    let numbers = numbers(harness);
    match (&outlines[..], &marks[..]) {
        ([], []) => Ok(None),
        ([outline], []) => {
            let row = numbers
                .iter()
                .find(|(_, rect)| outline.contains(rect.center()))
                .ok_or("The cursor's row has no number")?;
            Ok(Some(At::Row(row.0 - 1)))
        }
        ([], [mark]) => {
            let below = numbers
                .iter()
                .filter(|(_, rect)| rect.center().y > mark.center().y)
                .min_by(|a, b| a.1.top().total_cmp(&b.1.top()))
                .ok_or("No row is below the cursor's mark")?;
            Ok(Some(At::Gap(below.0 - 1)))
        }
        _ => Err(format!(
            "{} cursor rows and {} marks are drawn",
            outlines.len(),
            marks.len()
        )),
    }
}

/// The rows outlined as the cursor's, and the cursor's marks between rows.
pub(in crate::gui::dock) fn drawn(shape: &Shape, outlines: &mut Vec<Rect>, marks: &mut Vec<Rect>) {
    match shape {
        Shape::Rect(rect) if rect.fill == CURSOR => marks.push(rect.rect),
        Shape::Rect(rect)
            if rect.stroke.color == CURSOR
                && rect.stroke.width == 1.0
                && rect.fill == Color32::TRANSPARENT =>
        {
            outlines.push(rect.rect)
        }
        Shape::Vec(shapes) => (shapes.iter()).for_each(|shape| drawn(shape, outlines, marks)),
        _ => {}
    }
}
