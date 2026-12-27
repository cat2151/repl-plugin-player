//! The user's whole way: the `drum pattern` button, two steps placed and one removed with no
//! frame between for the snippet's tasks, and the cell run again as it was written. The same
//! pattern is made, loops and goes on being edited. A cell whose `mml:` was changed by hand
//! puts its own pattern into the Step Sequencer instead.
use super::{SILENT_DB, cell, pattern, press, record, while_making, write_back};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::Harness,
};
use eframe::egui::PointerButton;
use serde_json::json;
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// A test-owned `mml:` typed over the cell's, and how many notes it has. It sounds through to
/// its end, as the previews checked after this expect of the result, and leaves three steps in
/// a row empty for `heard.rs`.
const TYPED: (&str, usize) = ("'o3 l16 c r c r r r r d c c c r d r r d'", 8);

/// Runs the cell with the `mml:` from the editor with its key, and frames until its result
/// loops.
pub(super) fn run_cell(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let at = write_back::editor_point(harness)?;
    harness.click(at, PointerButton::Primary);
    press(
        harness,
        crate::keybinds::text(crate::keybinds::Command::RunCell),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while !crate::buffers::making() {
        if Instant::now() >= deadline {
            return Err("The cell run again makes nothing".into());
        }
        listen(harness, 10)?;
    }
    while_making::wait_made(harness, script)
}

pub(super) fn check(harness: &mut Harness, script: &Script, path: &Path) -> Result<(), String> {
    let errors_before = while_making::errors(harness)?.len();
    harness.editor.error.clear();
    let start = while_making::heads(harness, script)?;
    pattern::click(harness)?;
    listen(harness, 300)?;

    let (step, pitch, first) = write_back::empty_cell(harness, script)?;
    harness.click(first, PointerButton::Primary);
    let (kept_step, kept_pitch, second) = write_back::empty_cell(harness, script)?;
    harness.click(second, PointerButton::Primary);
    harness.click(first, PointerButton::Primary);
    while_making::wait_made(harness, script)?;
    let kept = (kept_step as f64, kept_pitch as f64);
    let edited = while_making::heads(harness, script)?;
    let edited_mml = write_back::literal(harness)?;

    run_cell(harness, script)?;
    let rerun = while_making::heads(harness, script)?;
    let rerun_mml = write_back::literal(harness)?;
    let heard = record(harness, script, path, 1500, |_| Ok(()))?;

    // The pane, not opened again, still writes to the cell.
    let (after, _) = while_making::place(harness, script)?;
    while_making::wait_made(harness, script)?;
    let after_heads = while_making::heads(harness, script)?;
    let after_mml = write_back::literal(harness)?;

    harness.editor.code = harness.editor.code.replace(&after_mml, TYPED.0);
    run_cell(harness, script)?;
    let typed = while_making::heads(harness, script)?;
    let typed_mml = write_back::literal(harness)?;
    let (onto, _) = while_making::place(harness, script)?;
    while_making::wait_made(harness, script)?;
    let onto_heads = while_making::heads(harness, script)?;
    let onto_mml = write_back::literal(harness)?;
    let clips = cell(harness, script, "placed")?["clips"].as_f64();

    let errors = while_making::errors(harness)?.split_off(errors_before);
    let case = json!({"removed": [step, pitch], "kept": kept, "after": after, "onto": onto,
        "heads": [start, edited, rerun, after_heads, typed, onto_heads],
        "mml": [edited_mml, rerun_mml, after_mml, typed_mml, onto_mml],
        "rerun_db": heard.rms_db(), "clips": clips,
        "errors": errors, "pane_error": harness.editor.error});
    control(harness)?
        .log
        .event("amen_break_rerun", case.clone())?;
    // `wait_made` compared the heads shown with the drum.mid made each time.
    if edited.len() != start.len() + 1
        || !edited.contains(&kept)
        || edited.contains(&(step as f64, pitch as f64))
        || rerun != edited
        || rerun_mml != edited_mml
        || heard.rms_db() <= SILENT_DB
        || after_heads.len() != edited.len() + 1
        || !after_heads.contains(&after)
        || after_mml == edited_mml
        || typed.len() != TYPED.1
        || typed_mml != TYPED.0
        || onto_heads.len() != TYPED.1 + 1
        || !onto_heads.contains(&onto)
        || onto_mml == TYPED.0
        || clips != Some(1.0)
        || !errors.is_empty()
        || !harness.editor.error.is_empty()
    {
        return Err(format!("The cell run again: {case}"));
    }
    Ok(())
}
