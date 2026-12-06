//! Rows of the imported track inserted and rewritten from the event list: `r` applies typed
//! words with `Enter` and drops them with `Escape`, `t` moves a row to the previous row's tick
//! plus a delta, `Shift+O` adds a copy of a row and `Ctrl+D` copies a measure to the next one.
//! The project's stored events follow the pane. The focused editor takes `r` as text.
use super::cells::{cell, invalid, settle, type_into};
use super::edit::{in_row, key_of, shown, stored, wait, NOTE_OFF, NOTE_ON};
use super::keys::press;
use crate::e2e_script::Script;
use crate::gui::dock::harness::{Harness, DEFAULT};
use eframe::egui::{self, Event, PointerButton};
use std::time::Duration;

/// D4's note-on, typed in place of C4's.
const D4: [u32; 2] = [0x4090_3E00, 0xC800_0000];

/// What was checked: the rows the inserts added, and the imported track's clip lengths in
/// samples before and after `Ctrl+D`. The imported track has, after `cells.rs`, C4 (ticks 0
/// to 240), B4 (120 to 360) and E5 (960 to 1440): six rows.
pub(super) struct Inserted {
    pub rows: usize,
    pub durations: [serde_json::Value; 2],
}

pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<Inserted, String> {
    let start = stored(harness, script)?;
    if start.len() != 6 {
        return Err(format!(
            "{} stored events before the inserts, not 6",
            start.len()
        ));
    }
    let c4 = harness.text("C4").ok_or("C4 is not drawn")?;
    harness.click(c4.center(), PointerButton::Primary);
    type_into(harness, "r", "40903e00 c8000000")?;
    wait(harness, "r on C4", |harness| {
        harness.text("C4").is_none() && harness.text("D4").is_some()
    })?;
    let applied = stored(harness, script)?;
    let d4: Vec<_> = (applied.iter())
        .filter(|(_, words)| key_of(words) == Some(62))
        .collect();
    if applied.len() != 6 || d4 != [&(0, D4.to_vec())] {
        return Err(format!("After r on C4 the project stores {applied:?}"));
    }

    press(harness, "r")?;
    harness.frame(DEFAULT, vec![Event::Text("40903f00 c8000000".into())]);
    press(harness, "Escape")?;
    settle(harness, Duration::from_millis(300));
    if harness.text("D#4").is_some() || harness.text("D4").is_none() {
        return Err("Escape applied the words typed after r".into());
    }
    if stored(harness, script)? != applied {
        return Err("Escape after r changed the project".into());
    }

    press(harness, "r")?;
    harness.frame(DEFAULT, vec![Event::Text("zz".into())]);
    if !invalid(harness) {
        return Err("r zz has no red frame".into());
    }
    press(harness, "Enter")?;
    settle(harness, Duration::from_millis(300));
    if !invalid(harness) || stored(harness, script)? != applied {
        return Err("Enter on r zz dropped the field or changed the project".into());
    }
    press(harness, "Escape")?;

    // E5 follows B4's note-off at tick 360.
    let e5 = harness.text("E5").ok_or("E5 is not drawn")?;
    harness.click(e5.center(), PointerButton::Primary);
    type_into(harness, "t", "120")?;
    wait(harness, "t 120 on E5", |harness| {
        let delta = cell(harness, "E5", "Delta");
        in_row(harness, "E5", "1:2:0") && delta.as_deref().map(str::trim) == Some("120")
    })?;
    let e5: Vec<_> = (stored(harness, script)?.into_iter())
        .filter(|(_, words)| key_of(words) == Some(76))
        .map(|(tick, words)| (tick, words[0] & 0xfff0_0000))
        .collect();
    if e5 != [(480, NOTE_ON), (1440, NOTE_OFF)] {
        return Err(format!("After t 120 on E5 its stored events are {e5:?}"));
    }

    let b4 = harness.text("B4").ok_or("B4 is not drawn")?;
    harness.click(b4.center(), PointerButton::Primary);
    press(harness, "Shift+O")?;
    wait(harness, "Shift+O on B4", |harness| {
        shown(harness) == 7 && harness.text_rects("B4").len() == 2
    })?;
    let b4_ons = |events: &[(u64, Vec<u32>)]| {
        (events.iter())
            .filter(|(tick, words)| {
                *tick == 120 && key_of(words) == Some(71) && words[0] & 0xfff0_0000 == NOTE_ON
            })
            .count()
    };
    let copied = stored(harness, script)?;
    if copied.len() != 7 || b4_ons(&copied) != 2 {
        return Err(format!("After Shift+O on B4 the project stores {copied:?}"));
    }

    let before = durations(harness, script)?;
    press(harness, "Ctrl+D")?;
    wait(harness, "Ctrl+D on measure 1", |harness| {
        shown(harness) == 14 && in_row(harness, "E5", "2:2:0")
    })?;
    if !in_row(harness, "D4", "1:1:0") || !in_row(harness, "D4", "2:1:0") {
        return Err("Ctrl+D did not copy D4 to 2:1:0".into());
    }
    let doubled = stored(harness, script)?;
    if doubled.len() != 14 || b4_ons(&doubled) != 2 {
        return Err(format!("After Ctrl+D the project stores {doubled:?}"));
    }
    let after = durations(harness, script)?;

    let editor = egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    let typed = |code: &str| code.matches('r').count();
    let was = typed(&harness.editor.code);
    press(harness, "r")?;
    if typed(&harness.editor.code) != was + 1 {
        return Err("r with the editor focused did not reach the editor".into());
    }
    settle(harness, Duration::from_millis(300));
    if invalid(harness) || stored(harness, script)? != doubled {
        return Err("r with the editor focused opened a field or changed the project".into());
    }
    Ok(Inserted {
        rows: 1 + 7,
        durations: [before, after],
    })
}

fn durations(harness: &mut Harness, script: &Script) -> Result<serde_json::Value, String> {
    let control = harness.editor.control.as_mut().unwrap();
    let text = control.eval(script.cell("clip durations")?, "E2E: event list clips")?;
    serde_json::from_str(&text).map_err(|e| format!("{text}: {e}"))
}
