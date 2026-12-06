//! Values typed into the cells of the imported track's rows: `Shift+V` sets a velocity and
//! `Ctrl+Z` undoes it, `.` sets it again on another note, `p`, `g` and `m` set its pitch,
//! duration and position; a text that reads as nothing gets a red frame and changes nothing.
//! The project's stored events follow the pane. The focused editor takes `Ctrl+Z`.
use super::edit::{key_of, stored, wait, Stored, NOTE_OFF, NOTE_ON};
use super::keys::press;
use crate::e2e_script::Script;
use crate::gui::dock::harness::{Harness, DEFAULT};
use eframe::egui::{self, epaint::Shape, Color32, Event, PointerButton, Rect};
use std::time::{Duration, Instant};

/// The frame `extensions/builtin/src/event_list/field.rs` draws around a text that reads as
/// no value.
const INVALID: Color32 = Color32::from_rgb(0xe0, 0x30, 0x30);
/// The second word of a MIDI 2.0 note-on with velocity 100 and 64.
const VELOCITY_100: u32 = 0xC800_0000;
const VELOCITY_64: u32 = 0x8000_0000;

/// Returns the values typed. The imported track has, after `edit.rs`, C4 (ticks 0 to 240),
/// B4 (120 to 360) and D4 (480 to 720).
pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<usize, String> {
    let c4 = harness.text("C4").ok_or("C4 is not drawn")?;
    harness.click(c4.center(), PointerButton::Primary);
    type_into(harness, "Shift+V", "64")?;
    wait(harness, "Shift+V 64 on C4", |harness| {
        cell(harness, "C4", "Velocity").as_deref() == Some("64")
    })?;
    expect_velocity(harness, script, 60, VELOCITY_64, "Shift+V 64 on C4")?;

    press(harness, "Ctrl+Z")?;
    wait(harness, "Ctrl+Z", |harness| {
        cell(harness, "C4", "Velocity").as_deref() == Some("100")
    })?;
    expect_velocity(harness, script, 60, VELOCITY_100, "Ctrl+Z")?;

    let d4 = harness.text("D4").ok_or("D4 is not drawn")?;
    harness.click(d4.center(), PointerButton::Primary);
    press(harness, ".")?;
    wait(harness, ". on D4", |harness| {
        cell(harness, "D4", "Velocity").as_deref() == Some("64")
    })?;
    expect_velocity(harness, script, 62, VELOCITY_64, ". on D4")?;

    type_into(harness, "p", "E5")?;
    wait(harness, "p E5 on D4", |harness| {
        harness.text("D4").is_none() && harness.text("E5").is_some()
    })?;
    expect_note(harness, script, "p E5", [(480, NOTE_ON), (720, NOTE_OFF)])?;

    type_into(harness, "g", "480")?;
    wait(harness, "g 480 on E5", |harness| {
        cell(harness, "E5", "Duration").as_deref() == Some("480")
    })?;
    expect_note(harness, script, "g 480", [(480, NOTE_ON), (960, NOTE_OFF)])?;

    type_into(harness, "m", "1:3:000")?;
    wait(harness, "m 1:3:000 on E5", |harness| {
        let mbt = cell(harness, "E5", "MBT").map(|text| text.replace(' ', ""));
        mbt.as_deref() == Some("1:3:0")
    })?;
    expect_note(
        harness,
        script,
        "m 1:3:000",
        [(960, NOTE_ON), (1440, NOTE_OFF)],
    )?;

    let before = stored(harness, script)?;
    press(harness, "Shift+V")?;
    harness.frame(DEFAULT, vec![Event::Text("abc".into())]);
    if !invalid(harness) {
        return Err("Shift+V abc has no red frame".into());
    }
    press(harness, "Enter")?;
    settle(harness, Duration::from_millis(300));
    if !invalid(harness) {
        return Err("Enter dropped the field of Shift+V abc".into());
    }
    if stored(harness, script)? != before {
        return Err("Enter on Shift+V abc changed the project".into());
    }
    press(harness, "Escape")?;
    if invalid(harness) {
        return Err("Escape kept the field of Shift+V abc".into());
    }

    let editor = egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    let state = history(harness, script)?;
    press(harness, "Ctrl+Z")?;
    settle(harness, Duration::from_millis(300));
    if history(harness, script)? != state || stored(harness, script)? != before {
        return Err("Ctrl+Z with the editor focused undid the project".into());
    }
    Ok(6)
}

/// Presses `key`, types `text` into the field it opens and presses `Enter`.
pub(super) fn type_into(harness: &mut Harness, key: &str, text: &str) -> Result<(), String> {
    press(harness, key)?;
    harness.frame(DEFAULT, vec![Event::Text(text.into())]);
    press(harness, "Enter")
}

/// The text of the row showing `name` in the column headed `header`.
pub(super) fn cell(harness: &Harness, name: &str, header: &str) -> Option<String> {
    let row = harness.text(name)?;
    let column = harness.text(header)?;
    let mut texts = vec![];
    for shape in harness.shapes() {
        collect(&shape.shape, &mut texts);
    }
    texts.into_iter().find_map(|(text, rect)| {
        let same_row = (rect.center().y - row.center().y).abs() < row.height() / 2.0;
        let same_column = rect.left() <= column.right() && rect.right() >= column.left();
        (same_row && same_column).then_some(text)
    })
}

fn collect(shape: &Shape, found: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Text(text) => found.push((
            text.galley.text().to_owned(),
            Rect::from_min_size(text.pos, text.galley.size()),
        )),
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, found)),
        _ => {}
    }
}

/// Whether a field with a red frame is drawn.
pub(super) fn invalid(harness: &Harness) -> bool {
    fn red(shape: &Shape) -> bool {
        match shape {
            Shape::Rect(rect) => rect.stroke.color == INVALID,
            Shape::Vec(shapes) => shapes.iter().any(red),
            _ => false,
        }
    }
    harness.shapes().iter().any(|shape| red(&shape.shape))
}

/// The stored note-on of `key` must have `second` as its second word.
fn expect_velocity(
    harness: &mut Harness,
    script: &Script,
    key: u32,
    second: u32,
    after: &str,
) -> Result<(), String> {
    let events = stored(harness, script)?;
    let on = events
        .iter()
        .find(|(_, words)| key_of(words) == Some(key) && words[0] & 0xfff0_0000 == NOTE_ON);
    match on {
        Some((_, words)) if words.get(1) == Some(&second) => Ok(()),
        found => Err(format!("After {after} the note-on of {key} is {found:?}")),
    }
}

/// E5's stored note-on and note-off must be at `expected` (tick, status), and D4 gone.
fn expect_note(
    harness: &mut Harness,
    script: &Script,
    after: &str,
    expected: [(u64, u32); 2],
) -> Result<(), String> {
    let events: Vec<Stored> = stored(harness, script)?;
    let of = |key| -> Vec<(u64, u32)> {
        (events.iter())
            .filter(|(_, words)| key_of(words) == Some(key))
            .map(|(tick, words)| (*tick, words[0] & 0xfff0_0000))
            .collect()
    };
    if of(76) != expected || !of(62).is_empty() {
        return Err(format!(
            "After {after} E5 is stored as {:?} and D4 as {:?}",
            of(76),
            of(62)
        ));
    }
    Ok(())
}

fn history(harness: &mut Harness, script: &Script) -> Result<String, String> {
    let control = harness.editor.control.as_mut().unwrap();
    control.eval(script.cell("history state")?, "E2E: event list history")
}

/// Reads the timeline again and draws a frame every 20 ms for `time`.
pub(super) fn settle(harness: &mut Harness, time: Duration) {
    let until = Instant::now() + time;
    while Instant::now() < until {
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
}
