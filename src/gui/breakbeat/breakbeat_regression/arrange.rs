//! `--e2e amen-break-arrange`: the result put in a song with the pane's `to timeline` button.
//! With the drum pattern open and a song on another track, a click repeats the result to the
//! song's end on a track of its own and loops it all, the pattern moved past it and leaving no
//! tempo in it. An effect taken out makes a new result, which loops in place of the one in the
//! song; a second click puts it there.
use super::{
    SILENT_DB, browse, cell, overlap, pattern, pick_with_keys, record, wait_for_result,
    while_making,
};
use crate::control::Control;
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::{DEFAULT, Harness},
};
use eframe::egui::{PointerButton, vec2};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    overlap::run_recorded(app, script, "amen-break-arrange", check)
}

/// Frames until the cell `arranged` gives a state `done` takes.
fn until(
    harness: &mut Harness,
    script: &Script,
    what: &str,
    done: impl Fn(&Value) -> bool,
) -> Result<Value, String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let state = cell(harness, script, "arranged")?;
        if done(&state) {
            return Ok(state);
        }
        if Instant::now() >= deadline {
            return Err(format!("{what}: {state}; {}", harness.editor.error));
        }
        listen(harness, 50)?;
    }
}

fn click(harness: &mut Harness, name: &str, button: PointerButton) -> Result<(), String> {
    let at = browse::scroll_to_text(harness, name, vec2(2.0, 6.0))?;
    harness.click(at, button);
    Ok(())
}

/// Clicks `to timeline`, and waits for a file other than those of `before` in the song.
fn arrange(harness: &mut Harness, script: &Script, before: &Value) -> Result<Value, String> {
    click(harness, "to timeline", PointerButton::Primary)?;
    until(harness, script, "Nothing was put in the song", |state| {
        state["track"].is_number() && state["files"] != before["files"] && state["playing"] == true
    })
}

fn spans(state: &Value, key: &str) -> Vec<(f64, f64)> {
    let list = state[key].as_array().into_iter().flatten();
    list.filter_map(|span| Some((span[0].as_f64()?, span[1].as_f64()?)))
        .collect()
}

/// What is wrong with the song `state`.
fn faults(state: &Value) -> Vec<&'static str> {
    let beats = spans(state, "spans");
    let end = beats.last().map_or(0.0, |span| span.1);
    let last = beats.last().map_or(0.0, |span| span.0);
    let song = spans(state, "song").first().map_or(0.0, |span| span.1);
    let pattern = spans(state, "pattern").first().map_or(0.0, |span| span.0);
    let joined = beats.windows(2).all(|two| two[0].1 == two[1].0);
    let checks = [
        (
            beats.first().is_some_and(|b| b.0 == 0.0) && joined,
            "beats not end to end",
        ),
        (
            end >= song * 0.99 && last < song,
            "not up to the song's end",
        ),
        (
            state["loop"][0] == 0.0 && state["loop"][1] == end,
            "the loop",
        ),
        (state["results"] == 0.0, "the result sounds as well"),
        (state["muted"] == false, "muted"),
        (pattern >= end, "the pattern in the song"),
        (
            state["tempos"] == json!([]),
            "a change of tempo in the song",
        ),
        (state["grid"] == "none", "the Step Sequencer's error"),
    ];
    let wrong = checks.into_iter().filter(|(right, _)| !right);
    wrong.map(|(_, what)| what).collect()
}

fn check(harness: &mut Harness, script: &Script, path: &Path) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    browse::stand_in();
    let picked = pick_with_keys(harness);
    wait_for_result(harness, script, picked)?;
    pattern::click(harness)?;
    pattern::wait_shown(harness, script)?;
    cell(harness, script, "add a song")?;
    let start = cell(harness, script, "arranged")?;

    let first = arrange(harness, script, &start)?;
    // The last beat, which a loop of the result alone would not reach.
    cell(harness, script, "mute the song")?;
    let last = spans(&first, "spans").last().map_or(0.0, |span| span.0);
    until(harness, script, "The last beat was not played", |state| {
        state["playhead"].as_f64().is_some_and(|at| at >= last)
    })?;
    let heard = record(harness, script, path, 1000, |_| Ok(()))?;

    let effect = browse::effects()?.first().cloned().ok_or("No effect")?;
    click(harness, &effect, PointerButton::Secondary)?;
    while_making::wait_made(harness, script)?;
    let made = until(harness, script, "No new result", |state| {
        state["results"] == 1.0 && state["playing"] == true
    })?;
    let second = arrange(harness, script, &first)?;

    let errors = while_making::errors(harness)?;
    let wrong = [faults(&first), faults(&second)];
    let case = json!({"first": first, "heard_db": heard.rms_db(), "made": made, "second": second,
        "wrong": wrong, "errors": errors, "pane_error": harness.editor.error});
    control(harness)?
        .log
        .event("amen_break_arrange", case.clone())?;
    if wrong.iter().any(|wrong| !wrong.is_empty())
        || heard.rms_db() <= SILENT_DB
        || made["muted"] != true
        || made["spans"] != first["spans"]
        || second["track"] != first["track"]
        || second["files"].as_array().map(Vec::len) != Some(1)
        || !errors.is_empty()
        || !harness.editor.error.is_empty()
    {
        return Err(format!("The result in a song: {case}"));
    }
    cell(harness, script, "stop playback")?;
    listen(harness, 300)?;
    cell(harness, script, "stop engine").map(drop)
}
