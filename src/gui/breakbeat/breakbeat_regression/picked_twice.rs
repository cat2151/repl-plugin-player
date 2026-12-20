//! The snippet picked twice into an empty editor: the two cells hold the same `mml:`, and the
//! steps placed go into that of the second, which runs, also after a `Ctrl+Z` in the editor.
use super::{pattern, pick_with_keys, press, while_making, write_back};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::{DEFAULT, Harness},
};
use eframe::egui::PointerButton;
use serde_json::json;
use std::time::{Duration, Instant};

/// Picks the snippet, and frames until it makes its buffers.
fn pick(harness: &mut Harness) -> Result<(), String> {
    let inputs = control(harness)?.log.execution;
    pick_with_keys(harness);
    let deadline = Instant::now() + Duration::from_secs(20);
    while control(harness)?.log.execution == inputs || !crate::buffers::making() {
        if Instant::now() >= deadline {
            return Err("The snippet picked makes nothing".into());
        }
        listen(harness, 10)?;
    }
    Ok(())
}

pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let errors_before = while_making::errors(harness)?.len();
    harness.editor.error.clear();
    harness.editor.code.clear();
    harness.settle(DEFAULT);
    pick(harness)?;
    pick(harness)?;
    while_making::wait_made(harness, script)?;
    pattern::click(harness)?;
    pattern::wait_shown(harness, script)?;
    let code = harness.editor.code.clone();
    let picked = write_back::literals(harness)?;

    while_making::place(harness, script)?;
    while_making::wait_made(harness, script)?;
    let placed = write_back::literals(harness)?;
    let placed_code = harness.editor.code.clone();

    let at = write_back::editor_point(harness)?;
    harness.click(at, PointerButton::Primary);
    press(harness, "Ctrl+Z");
    let undone = harness.editor.code == code;

    while_making::place(harness, script)?;
    while_making::wait_made(harness, script)?;
    let again = write_back::literals(harness)?;

    let errors = while_making::errors(harness)?.split_off(errors_before);
    let case = json!({"picked": picked, "placed": placed, "undone": undone, "again": again,
        "errors": errors, "pane_error": harness.editor.error});
    control(harness)?
        .log
        .event("amen_break_picked_twice", case.clone())?;
    let same = |literals: &[String]| literals.len() == 2 && literals[0] == literals[1];
    // All but the second cell's literal is as it was.
    let only_second = |code_now: &str, literals: &[String]| {
        let second = code.rfind(&picked[1]).unwrap_or_default();
        let (before, after) = (&code[..second], &code[second + picked[1].len()..]);
        literals.len() == 2
            && literals[1] != picked[1]
            && code_now == format!("{before}{}{after}", literals[1])
    };
    if !same(&picked)
        || !only_second(&placed_code, &placed)
        || !undone
        || !only_second(&harness.editor.code, &again)
        || again == placed
        || !errors.is_empty()
        || !harness.editor.error.is_empty()
    {
        return Err(format!("The snippet picked twice: {case}"));
    }
    Ok(())
}
