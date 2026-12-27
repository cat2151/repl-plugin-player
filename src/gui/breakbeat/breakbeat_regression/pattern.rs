//! The `drum pattern` button clicked in the pane: the Step Sequencer opens in the dock with
//! the notes of `drum.mid`, whose track is silent while the result loops and sounds an
//! audition. What the pattern holds is read from `drum.mid`, not asserted, and may be of any
//! number of measures: the pane shows one of them.
use super::{SILENT_DB, browse, cell, press, record};
use crate::e2e_script::Script;
use crate::extension::STEP_SEQUENCER;
use crate::gui::dock::{
    Pane,
    e2e_engine::{control, listen},
    harness::Harness,
};
use eframe::egui::{PointerButton, vec2};
use midly::{MidiMessage, Smf, Timing, TrackEventKind};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

const CASE: &str = "amen-break";
pub(super) const INSTANCE: &str = "drum-pattern";
/// Sixteenths in a measure.
pub(super) const STEPS: f64 = 16.0;

/// Clicks the pane's `drum pattern` button.
pub(super) fn click(harness: &mut Harness) -> Result<(), String> {
    let at = browse::scroll_to_text(harness, "drum pattern", vec2(8.0, 6.0))?;
    harness.click(at, PointerButton::Primary);
    Ok(())
}

/// The (sixteenth, pitch) of every Note On in `drum.mid`, in order.
pub(super) fn phrase() -> Result<Vec<(f64, u8)>, String> {
    let bytes = browse::buffer("drum.mid")?.ok_or("No drum.mid buffer")?;
    let smf = Smf::parse(&bytes).map_err(|e| format!("drum.mid: {e}"))?;
    let Timing::Metrical(division) = smf.header.timing else {
        return Err("drum.mid has no ticks per beat".into());
    };
    let step = f64::from(u16::from(division)) / 4.0;
    let mut notes = Vec::new();
    for track in &smf.tracks {
        let mut tick = 0_u32;
        for event in track {
            tick += u32::from(event.delta);
            if let TrackEventKind::Midi {
                message: MidiMessage::NoteOn { key, vel },
                ..
            } = event.kind
                && u8::from(vel) > 0
            {
                notes.push((f64::from(tick) / step, u8::from(key)));
            }
        }
    }
    notes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    Ok(notes)
}

/// Frames until the Step Sequencer is in the dock showing the notes `drum.mid` has in the
/// measure shown; its state.
pub(super) fn wait_shown(harness: &mut Harness, script: &Script) -> Result<Value, String> {
    let pane = Pane::ExtensionInstance {
        name: STEP_SEQUENCER.into(),
        id: INSTANCE.into(),
    };
    let phrase = phrase()?;
    let mut expected = Vec::new();
    // The making that runs ends first, then the kit's plugin is created.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut seen = json!(null);
    while Instant::now() < deadline {
        listen(harness, 50)?;
        if !harness.in_tree(&pane) {
            continue;
        }
        seen = cell(harness, script, "pattern")?;
        let heads: Vec<(f64, u8)> =
            serde_json::from_value(seen["heads"].clone()).unwrap_or_default();
        let Some(page) = seen["page"].as_f64() else {
            continue;
        };
        expected = (phrase.iter())
            .map(|(step, pitch)| (step - page * STEPS, *pitch))
            .filter(|(step, _)| (0.0..STEPS).contains(step))
            .collect();
        if !heads.is_empty() && heads == expected && seen["error"] == "none" {
            return Ok(seen);
        }
    }
    Err(format!(
        "The Step Sequencer (in the dock: {}) does not show {expected:?}: {seen}",
        harness.in_tree(&pane)
    ))
}

/// With the result looping: the button opens the pattern, which the loop does not play.
pub(super) fn check(harness: &mut Harness, script: &Script, path: &Path) -> Result<(), String> {
    let clicked = Instant::now();
    click(harness)?;
    let shown = wait_shown(harness, script)?;
    let shown_ms = clicked.elapsed().as_millis();

    cell(harness, script, "mute the result")?;
    listen(harness, 300)?;
    // Longer than the loop, whose end is the result's.
    let seconds = shown["loop"]["seconds"]
        .as_f64()
        .ok_or(format!("No loop: {shown}"))?;
    let muted = record(
        harness,
        script,
        path,
        (seconds * 1000.0) as u64 + 500,
        |_| Ok(()),
    )?;
    let auditioned = record(harness, script, path, 600, |harness| {
        cell(harness, script, "audition the first note").map(drop)
    })?;
    cell(harness, script, "unmute the result")?;

    // Without a loop before it, the loop is the one `Ctrl+P` sets.
    cell(harness, script, "startup keys")?;
    cell(harness, script, "clear the loop")?;
    press(harness, "Ctrl+P");
    listen(harness, 300)?;
    let replayed = cell(harness, script, "pattern")?["loop"].clone();

    // Asked for again, the same clip is shown.
    click(harness)?;
    listen(harness, 300)?;
    let again = wait_shown(harness, script)?;
    let case = json!({"shown_ms": shown_ms, "shown": shown, "muted_db": muted.rms_db(),
        "muted_seconds": muted.seconds(), "auditioned_db": auditioned.rms_db(),
        "after_ctrl_p": replayed, "clip_again": again["clipId"]});
    control(harness)?
        .log
        .event("amen_break_pattern", case.clone())?;
    let loops_the_result = |state: &Value| {
        state["enabled"] == true && state["playing"] == true && state["end"] == state["resultEnd"]
    };
    if !loops_the_result(&shown["loop"])
        || !loops_the_result(&replayed)
        || muted.seconds() < seconds
        || muted.rms_db() > SILENT_DB
        || auditioned.rms_db() <= SILENT_DB
        || again["clipId"] != shown["clipId"]
    {
        return Err(format!("{CASE}: the drum pattern: {case}"));
    }
    Ok(())
}

/// The kit the pattern's track plays.
pub(super) fn kit(harness: &mut Harness, script: &Script) -> Result<Value, String> {
    let kit = cell(harness, script, "pattern")?["kit"].clone();
    if kit.as_str().is_none_or(str::is_empty) {
        return Err(format!("The pattern's track has no kit: {kit}"));
    }
    Ok(kit)
}
