//! A step placed with the mouse in the third measure of a phrase of four: that measure alone
//! plays, once and from its head; the note goes into that measure of the cell's `mml:` and
//! of `drum.mid`, and everything is made again.
use super::{
    SILENT_DB, browse, cell, pattern, press, record,
    rerun::run_cell,
    while_making::{errors, wait_made},
    write_back,
};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::Harness,
};
use eframe::egui::PointerButton;
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// A test-owned `mml:` typed over the cell's: four measures, no two next to each other alike.
const TYPED: &str = "'o3 l16 c r8. d r8. c r8. d r8. c r8. d r8. c c r8 d r8. \
                     c r8. c r8. d r8. d r8. c r8. d r8. c r8. d d r8'";
/// The measure edited, 0 being the phrase's first.
const MEASURE: f64 = 2.0;
/// How long it lasts: the pattern plays at 120.
const MEASURE_SECONDS: f64 = 2.0;
/// Its end is looped over this long until the transport is seen to have passed it.
const TAIL_SECONDS: f64 = 0.04;

/// Where the transport plays, as (the pattern's measure, seconds into it), `None` for the
/// measure elsewhere, from the edited measure's start until everything is made again.
fn play(harness: &mut Harness, script: &Script) -> Result<Vec<(Option<f64>, f64)>, String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut played = Vec::new();
    while !crate::buffers::making() {
        if Instant::now() >= deadline {
            return Err(format!("Nothing is made after the edit; played {played:?}"));
        }
        let at = cell(harness, script, "playhead")?;
        // Before the edit is read, the result still loops.
        if !played.is_empty() || !at["measure"].is_null() {
            played.push((
                at["measure"].as_f64(),
                at["seconds"].as_f64().unwrap_or_default(),
            ));
        }
        listen(harness, 10)?;
    }
    Ok(played)
}

/// The key of `command` once for each measure between the first and the edited one.
fn turn(harness: &mut Harness, command: crate::keybinds::Command) {
    for _ in 0..MEASURE as usize {
        press(harness, crate::keybinds::text(command));
    }
}

pub(super) fn check(harness: &mut Harness, script: &Script, path: &Path) -> Result<(), String> {
    let errors_before = errors(harness)?.len();
    harness.editor.error.clear();
    let before = write_back::literal(harness)?;
    harness.editor.code = harness.editor.code.replace(&before, TYPED);
    run_cell(harness, script)?;

    let first = cell(harness, script, "pattern")?["measure"].clone();
    let label = format!("meas. {}", first.as_f64().unwrap_or_default());
    let at = (harness.text(&label)).ok_or(format!("No {label} in the toolbar"))?;
    harness.click(at.center(), PointerButton::Primary);
    turn(harness, crate::keybinds::Command::StepPageNext);
    let page = pattern::wait_shown(harness, script)?["page"].clone();
    let notes = pattern::phrase()?;
    let drum = browse::buffer("drum.wav")?;

    cell(harness, script, "mute the result")?;
    let (step, pitch, at) = write_back::empty_cell(harness, script)?;
    let mut played = Vec::new();
    let heard = record(harness, script, path, 0, |harness| {
        harness.click(at, PointerButton::Primary);
        played = play(harness, script)?;
        Ok(())
    })?;
    cell(harness, script, "unmute the result")?;
    wait_made(harness, script)?;
    // The checks after this one start from the first measure.
    turn(harness, crate::keybinds::Command::StepPagePrev);
    let back = pattern::wait_shown(harness, script)?["page"].clone();

    let mut expected = notes.clone();
    expected.push((MEASURE * pattern::STEPS + step as f64, pitch as u8));
    expected.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let made = pattern::phrase()?;
    let mml = write_back::literal(harness)?;
    let elsewhere = played.iter().filter(|(m, _)| *m != Some(MEASURE)).count();
    let seconds: Vec<f64> = played.iter().map(|(_, seconds)| *seconds).collect();
    let again = (seconds.windows(2)).any(|two| two[1] < two[0] - TAIL_SECONDS);
    let last = seconds.iter().copied().fold(0.0, f64::max);
    let errors = errors(harness)?.split_off(errors_before);
    let case: Value = json!({"page": page, "back": back, "placed": [step, pitch], "looks": played.len(),
        "elsewhere": elsewhere, "first_seconds": seconds.first(), "last_seconds": last,
        "again": again, "heard_db": heard.rms_db(), "notes": [notes.len(), made.len()],
        "mml": mml, "errors": errors, "pane_error": harness.editor.error});
    control(harness)?
        .log
        .event("amen_break_later_measure", case.clone())?;
    if page.as_f64() != Some(MEASURE)
        || back.as_f64() != Some(0.0)
        || elsewhere != 0
        || again
        || seconds.first().is_none_or(|head| *head > 0.2)
        || last < MEASURE_SECONDS - 2.0 * TAIL_SECONDS
        || heard.rms_db() <= SILENT_DB
        || made != expected
        || mml == TYPED
        || browse::buffer("drum.wav")? == drum
        || !errors.is_empty()
        || !harness.editor.error.is_empty()
    {
        return Err(format!("A step in a later measure: {case}; notes {made:?}"));
    }
    Ok(())
}
