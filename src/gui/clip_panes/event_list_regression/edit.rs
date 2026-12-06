//! The imported track's events edited from the event list: `d` removes a note-on with its
//! note-off, `q` moves an off-grid note to the sixteenth and `c` keeps only the selected
//! rows; the project's stored events follow the pane. The focused editor takes `d` as text.
use super::keys::{cursor, press, At};
use super::playing::numbers;
use super::{INSTANCE, NAME, ROWS};
use crate::e2e_script::Script;
use crate::gui::dock::harness::{Harness, DEFAULT};
use eframe::egui::{self, PointerButton};
use serde_json::Value;
use std::time::{Duration, Instant};

/// Rows of the imported track (see `keys.rs`): E4's note-on.
const E4: usize = 6;
/// The MIDI 2.0 note-on and note-off status of the first word.
pub(super) const NOTE_ON: u32 = 0x4090_0000;
pub(super) const NOTE_OFF: u32 = 0x4080_0000;

/// A stored event: its tick in the clip and its words.
pub(super) type Stored = (u64, Vec<u32>);

/// Returns the edits checked.
pub(super) fn check(harness: &mut Harness, script: &Script, listed: &str) -> Result<usize, String> {
    let control = harness.editor.control.as_mut().unwrap();
    control.run(script.cell("edit rows")?)?;
    let key = (NAME.to_owned(), Some(INSTANCE.to_owned()));
    wait(harness, "the imported track's rows", |harness| {
        harness.editor.clip_panes.track(&key) == Some(listed)
            && shown(harness) == ROWS
            && !harness.text_rects("G4").is_empty()
    })?;
    let before = stored(harness, script)?;
    if before.len() != ROWS {
        return Err(format!("{} stored events, not {ROWS}", before.len()));
    }
    let (_, row) = *numbers(harness).first().ok_or("No row to click")?;
    harness.click(row.center(), PointerButton::Primary);
    walk(harness, &["Home", "j", "j", "j", "j", "j", "j"], E4)?;

    press(harness, "d")?;
    wait(harness, "d on E4", |harness| {
        shown(harness) == ROWS - 2 && harness.text_rects("E4").is_empty()
    })?;
    let after = stored(harness, script)?;
    if after.len() != ROWS - 2 || after.iter().any(|(_, words)| key_of(words) == Some(64)) {
        return Err(format!("After d on E4 the project stores {after:?}"));
    }

    harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .run(script.cell("add an off-grid note")?)?;
    wait(harness, "B4 at 1:1:130", |harness| {
        shown(harness) == ROWS && in_row(harness, "B4", "1:1:130")
    })?;
    let b4 = harness.text("B4").ok_or("B4 is not drawn")?;
    harness.click(b4.center(), PointerButton::Primary);
    press(harness, "q")?;
    wait(harness, "q on B4", |harness| {
        in_row(harness, "B4", "1:1:120")
    })?;
    let b4_ticks: Vec<_> = (stored(harness, script)?.into_iter())
        .filter(|(_, words)| key_of(words) == Some(71))
        .map(|(tick, words)| (tick, words[0] & 0xfff0_0000))
        .collect();
    if b4_ticks != [(120, NOTE_ON), (360, NOTE_OFF)] {
        return Err(format!("After q on B4 its stored events are {b4_ticks:?}"));
    }

    // C4's note-on to D4's note-off, with B4 between them: six rows.
    let c4 = harness.text("C4").ok_or("C4 is not drawn")?;
    harness.click(c4.center(), PointerButton::Primary);
    walk(harness, &["s", "j", "j", "j", "j", "j"], 7)?;
    press(harness, "c")?;
    wait(harness, "c over C4 to D4", |harness| shown(harness) == 6)?;
    let mut kept: Vec<_> = (stored(harness, script)?.iter())
        .map(|(_, words)| (key_of(words), words[0] & 0xfff0_0000))
        .collect();
    kept.sort_unstable();
    let notes = [60, 62, 71].map(Some);
    let expected: Vec<_> = notes
        .iter()
        .flat_map(|key| [(*key, NOTE_OFF), (*key, NOTE_ON)])
        .collect();
    if kept != expected {
        return Err(format!(
            "After c the project stores {kept:?}, not {expected:?}"
        ));
    }

    let editor = egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    let typed = |code: &str| code.matches('d').count();
    let was = typed(&harness.editor.code);
    press(harness, "d")?;
    if typed(&harness.editor.code) != was + 1 {
        return Err("d with the editor focused did not reach the editor".into());
    }
    let until = Instant::now() + Duration::from_millis(300);
    while Instant::now() < until {
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
    if stored(harness, script)?.len() != 6 {
        return Err("d with the editor focused removed events".into());
    }
    Ok(3)
}

/// Presses `keys` one after another; the cursor must then be on `row`.
fn walk(harness: &mut Harness, keys: &[&str], row: usize) -> Result<(), String> {
    for key in keys {
        press(harness, key)?;
    }
    match cursor(harness, shown(harness))? {
        Some(At::Row(found)) if found == row => Ok(()),
        found => Err(format!(
            "After {keys:?}: the cursor is {found:?}, not row {row}"
        )),
    }
}

/// The number of the last row shown; every row of these tracks fits the pane.
pub(super) fn shown(harness: &Harness) -> usize {
    let numbers = numbers(harness).into_iter().map(|(number, _)| number);
    numbers.max().unwrap_or(0)
}

/// Whether the row with the text `name` also shows `cell`, without the spaces that
/// right-align MBT's parts.
pub(super) fn in_row(harness: &Harness, name: &str, cell: &str) -> bool {
    let rows = harness.text_rects(name);
    let cells = super::text_rects(harness, cell);
    rows.iter().any(|row| {
        let near =
            |rect: &egui::Rect| (rect.center().y - row.center().y).abs() < row.height() / 2.0;
        cells.iter().any(near)
    })
}

/// The key of a MIDI 2.0 note-on or note-off.
pub(super) fn key_of(words: &[u32]) -> Option<u32> {
    let first = *words.first()?;
    matches!(first & 0xfff0_0000, NOTE_ON | NOTE_OFF).then_some((first >> 8) & 0x7f)
}

pub(super) fn stored(harness: &mut Harness, script: &Script) -> Result<Vec<Stored>, String> {
    let control = harness.editor.control.as_mut().unwrap();
    let text = control.eval(script.cell("stored events")?, "E2E: event list stored")?;
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("{text}: {e}"))?;
    let number = |value: &Value| value.as_f64().filter(|n| *n >= 0.0).map(|n| n as u64);
    let event = |event: &Value| -> Option<Stored> {
        let words = event[1]
            .as_array()?
            .iter()
            .map(|word| Some(number(word)? as u32));
        Some((number(&event[0])?, words.collect::<Option<_>>()?))
    };
    let events = value.as_array().ok_or(format!("No events in {text}"))?;
    (events.iter())
        .map(|item| event(item).ok_or(format!("{item} is no event")))
        .collect()
}

/// Reads the timeline again and draws a frame every 20 ms until `done`, for at most four
/// seconds.
pub(super) fn wait(
    harness: &mut Harness,
    what: &str,
    mut done: impl FnMut(&Harness) -> bool,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        if done(harness) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "Timed out waiting for {what}: {} rows",
                shown(harness)
            ));
        }
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
}
