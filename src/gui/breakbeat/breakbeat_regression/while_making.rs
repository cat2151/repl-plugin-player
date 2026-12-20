//! Steps placed and undone in the Step Sequencer while the renders run: each is in the clip
//! right after its click or key, and what is made last holds them all. `Ctrl+Z` after a making
//! takes back the step placed last and leaves the result.
use super::{cell, pattern, press, write_back};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::Harness,
};
use eframe::egui::PointerButton;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub(super) type Head = (f64, f64);

pub(super) fn heads(harness: &mut Harness, script: &Script) -> Result<Vec<Head>, String> {
    let shown = cell(harness, script, "pattern")?;
    serde_json::from_value(shown["heads"].clone()).map_err(|e| format!("heads: {e}: {shown}"))
}

/// Task errors reported so far.
pub(super) fn errors(harness: &mut Harness) -> Result<Vec<String>, String> {
    let results = control(harness)?.results.iter();
    Ok(results
        .filter(|r| r.error)
        .map(|r| r.body.clone())
        .collect())
}

/// Frames until a render holds its history step open, then for `ms` more, within the render
/// unless the snippet's kit and effect are done sooner.
fn wait_rendering(harness: &mut Harness, script: &Script, ms: u64) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    let open = |harness: &mut Harness| {
        cell(harness, script, "history step open").map(|open| open == json!(true))
    };
    while !open(harness)? {
        if Instant::now() >= deadline {
            return Err("No render began after the edit".into());
        }
        listen(harness, 10)?;
    }
    listen(harness, ms)?;
    // A drum render and a slice render follow each other: wait for the next when between.
    while crate::buffers::making() && !open(harness)? {
        if Instant::now() >= deadline {
            return Err(format!("No render runs {ms} ms after the first began"));
        }
        listen(harness, 10)?;
    }
    Ok(())
}

/// Frames until nothing is made and the one result loops, its `drum.mid` the notes shown.
pub(super) fn wait_made(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(60);
    // An edit is seen by the snippet's task within a few frames.
    listen(harness, 200)?;
    loop {
        listen(harness, 50)?;
        if !crate::buffers::making() {
            let placed = cell(harness, script, "placed")?;
            if placed["clips"].as_f64() == Some(1.0) && placed["playing"] == true {
                break;
            }
        }
        if Instant::now() >= deadline {
            return Err("No result loops after the edits".into());
        }
    }
    pattern::wait_shown(harness, script).map(drop)
}

/// Clicks an empty cell; the note's place and the ms until it is in the clip.
pub(super) fn place(harness: &mut Harness, script: &Script) -> Result<(Head, u128), String> {
    let (step, pitch, at) = write_back::empty_cell(harness, script)?;
    let head = (step as f64, pitch as f64);
    let clicked = Instant::now();
    harness.click(at, PointerButton::Primary);
    let ms = clicked.elapsed().as_millis();
    if !heads(harness, script)?.contains(&head) {
        let error = &harness.editor.error;
        return Err(format!("One click did not place {head:?}: {error:?}"));
    }
    Ok((head, ms))
}

/// `Ctrl+Z` in the pane; the ms it took.
fn undo(harness: &mut Harness) -> u128 {
    let pressed = Instant::now();
    press(
        harness,
        crate::keybinds::text(crate::keybinds::Command::StepUndo),
    );
    pressed.elapsed().as_millis()
}

pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let errors_before = errors(harness)?.len();
    harness.editor.error.clear();
    let literals = |harness: &Harness| write_back::literal(harness);
    let (start, start_mml) = (heads(harness, script)?, literals(harness)?);

    // Each later step cancels the render of the one before, early and late in it.
    let mut placed = vec![place(harness, script)?];
    for ms in [0, 500, 1000] {
        wait_rendering(harness, script, ms)?;
        placed.push(place(harness, script)?);
    }
    wait_made(harness, script)?;
    let (made, made_mml) = (heads(harness, script)?, literals(harness)?);

    // One more step, made and undone: the result stays and the cell goes back.
    let last = place(harness, script)?;
    wait_made(harness, script)?;
    let last_mml = literals(harness)?;
    let undo_ms = undo(harness);
    let undone = heads(harness, script)?;
    let clips = cell(harness, script, "placed")?["clips"].as_f64();

    // The others undone while the render after the first undo runs.
    wait_rendering(harness, script, 300)?;
    let undone_mml = literals(harness)?;
    let rendering_undo_ms: Vec<_> = placed.iter().map(|_| undo(harness)).collect();
    let back = heads(harness, script)?;
    wait_made(harness, script)?;
    let back_mml = literals(harness)?;

    let errors = errors(harness)?.split_off(errors_before);
    let case: Value = json!({"placed": placed, "last": last, "undo_ms": undo_ms,
        "rendering_undo_ms": rendering_undo_ms, "clips_after_undo": clips,
        "mml": [start_mml, made_mml, last_mml, undone_mml, back_mml],
        "errors": errors, "pane_error": harness.editor.error});
    control(harness)?
        .log
        .event("amen_break_while_making", case.clone())?;
    if !placed.iter().all(|(head, _)| made.contains(head))
        || made.len() != start.len() + placed.len()
        || last_mml == made_mml
        || undone != made
        || undone_mml != made_mml
        || clips != Some(1.0)
        || back != start
        || back_mml != start_mml
        || !errors.is_empty()
        || !harness.editor.error.is_empty()
    {
        return Err(format!(
            "Edits while making: {case}; notes {start:?} -> {made:?} -> {undone:?} -> {back:?}"
        ));
    }
    Ok(())
}
