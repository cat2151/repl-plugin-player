//! A step clicked in the Step Sequencer plays its measure once, from its head and without the
//! effect, before everything is made again and the result loops: heard on the master, with the
//! result muted, soon after the click. The step sounds in it once placed and no longer once
//! removed. Clicks that follow each other play the measure from its head each time, and
//! everything is made once after the last.
use super::{Wav, cell, pattern, while_making, write_back};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{call, control, listen},
    harness::Harness,
};
use eframe::egui::{PointerButton, Pos2};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// From a click to the head of the measure.
const HEARD_WITHIN_MS: f64 = 150.0;
/// How much louder a step with the note is than without it.
const PLACED_DB: f64 = 3.0;
const STEP_SECONDS: f64 = 0.125;
/// The part around a step searched for its loudest `ATTACK_SECONDS`: the head is known only to
/// some 30 ms, and the steps beside are empty. The attack tells an acoustic drum from what
/// rings on under it; soon after, both are as loud.
const MEASURED: [f64; 2] = [-0.4, 0.8];
const ATTACK_SECONDS: f64 = 0.025;

/// Clicks `at`, and frames for `ms`: when the measure's head was played. It is the time of a
/// look less the playhead then, so one in the measure played before the click is none.
fn click(
    harness: &mut Harness,
    script: &Script,
    at: Pos2,
    ms: u64,
) -> Result<(Instant, f64), String> {
    let clicked = Instant::now();
    harness.click(at, PointerButton::Primary);
    let mut head = None;
    while clicked.elapsed() < Duration::from_millis(ms) {
        listen(harness, 10)?;
        let Some(played) = cell(harness, script, "measure heard")?.as_f64() else {
            continue;
        };
        let looked = Instant::now();
        if head.is_none() && clicked.elapsed().as_secs_f64() > played {
            head = looked.checked_sub(Duration::from_secs_f64(played));
        }
    }
    let head = head.ok_or(format!("No measure in {ms} ms after the click"))?;
    Ok((head, (head - clicked).as_secs_f64() * 1000.0))
}

/// Clicks `at` with the master recorded through the measure: the ms to its head, and the
/// loudness of the attack at `step` in it.
fn recorded(
    harness: &mut Harness,
    script: &Script,
    path: &Path,
    at: Pos2,
    step: u64,
) -> Result<(f64, f64), String> {
    let to = json!({"path": path.to_string_lossy()});
    call(harness, script, "record", &to)?;
    let (head, ms) = click(harness, script, at, 1500)?;
    cell(harness, script, "stop recording")?;
    let since_head = head.elapsed().as_secs_f64();
    let wav = Wav::read(path)?;
    let at = |part: f64| wav.seconds() - since_head + (step as f64 + part) * STEP_SECONDS;
    let frame = |seconds: f64| ((seconds * f64::from(wav.rate)) as usize).min(wav.frames.len());
    let rate = wav.rate;
    let attack = (ATTACK_SECONDS * f64::from(rate)) as usize;
    let loudest = wav.frames[frame(at(MEASURED[0]))..frame(at(MEASURED[1]))]
        .chunks_exact(attack)
        .map(|frames| {
            let frames = frames.to_vec();
            Wav { rate, frames }.rms_db()
        })
        .max_by(f64::total_cmp)
        .ok_or("The recording ends before the step")?;
    while_making::wait_made(harness, script)?;
    Ok((ms, loudest))
}

fn renders(harness: &mut Harness, script: &Script) -> Result<f64, String> {
    let sample = cell(harness, script, "sample")?;
    sample["renders"]
        .as_f64()
        .ok_or(format!("No count: {sample}"))
}

pub(super) fn check(harness: &mut Harness, script: &Script, path: &Path) -> Result<(), String> {
    let errors_before = while_making::errors(harness)?.len();
    harness.editor.error.clear();
    cell(harness, script, "watch renders")?;
    cell(harness, script, "mute the result")?;
    let start = while_making::heads(harness, script)?;

    // Between steps without a note, as MEASURED reaches into them; the drum of the phrase's last note, not a cymbal the checks
    // before placed, which would drown in the ringing of those.
    let silent = |step: u64| !start.iter().any(|head| head.0 == step as f64);
    let last = start.last().ok_or("The pattern has no note")?.1;
    let (step, pitch, at) = write_back::empty_cell_where(harness, script, |step, pitch| {
        (1..11).contains(&step) && (step - 1..=step + 1).all(silent) && pitch as f64 == last
    })?;
    let before = renders(harness, script)?;
    let placed = recorded(harness, script, path, at, step)?;
    let per_making = renders(harness, script)? - before;
    let removed = recorded(harness, script, path, at, step)?;
    let again = recorded(harness, script, path, at, step)?;
    let looped = cell(harness, script, "pattern")?["loop"].clone();

    let before = renders(harness, script)?;
    let mut heard_ms = Vec::new();
    let mut four = Vec::new();
    for _ in 0..4 {
        let (step, pitch, at) = write_back::empty_cell(harness, script)?;
        four.push((step as f64, pitch as f64));
        heard_ms.push(click(harness, script, at, 500)?.1);
    }
    let made_between = renders(harness, script)? - before;
    while_making::wait_made(harness, script)?;
    let made = while_making::heads(harness, script)?;
    let made_once = renders(harness, script)? - before;

    // While everything is made again, the render is taken back first.
    let (_, _, at) = write_back::empty_cell(harness, script)?;
    harness.click(at, PointerButton::Primary);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !crate::buffers::making() {
        if Instant::now() >= deadline {
            return Err("Nothing is made after the measure".into());
        }
        listen(harness, 10)?;
    }
    listen(harness, 300)?;
    let (_, _, at) = write_back::empty_cell(harness, script)?;
    let while_rendering = click(harness, script, at, 1000)?.1;
    while_making::wait_made(harness, script)?;
    cell(harness, script, "unmute the result")?;

    let errors = while_making::errors(harness)?.split_off(errors_before);
    let case: Value = json!({"step": step, "pitch": pitch, "placed": placed, "removed": removed,
        "placed_again": again, "loop": looped, "four": four, "four_heard_ms": heard_ms,
        "renders": [per_making, made_between, made_once], "while_rendering_ms": while_rendering,
        "errors": errors, "pane_error": harness.editor.error});
    control(harness)?
        .log
        .event("amen_break_heard", case.clone())?;
    let soon = |ms: f64| ms <= HEARD_WITHIN_MS;
    if ![placed.0, removed.0, again.0].into_iter().all(soon)
        || !heard_ms.into_iter().all(soon)
        || placed.1 < removed.1 + PLACED_DB
        || again.1 < removed.1 + PLACED_DB
        || looped["playing"] != true
        || looped["enabled"] != true
        || looped["end"] != looped["resultEnd"]
        || !four.iter().all(|head| made.contains(head))
        || per_making < 1.0
        || made_between != 0.0
        || made_once != per_making
        || !errors.is_empty()
        || !harness.editor.error.is_empty()
    {
        return Err(format!("The edited measure heard: {case}"));
    }
    pattern::wait_shown(harness, script).map(drop)
}
