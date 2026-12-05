//! `--e2e pattern-list`: the user's way through the Pattern list pane. `+` on track 0 twice
//! makes two patterns holding C4, each shown in the open step sequencer pane; a click
//! auditions the first and shows it there too, the step sequencer places E4 in its clip, a click on the second and
//! one on the first again loop C4 and E4 from the pattern, and the plugin hears C4; a placed
//! G4 is taken back into the pattern and its undo takes it out.
//! The test-owned cells are `tests/e2e/pattern-list.js`.
use super::{
    arpeggiator_regression::{control, listen},
    harness::{Harness, DEFAULT},
    Pane,
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{PointerButton, Rect};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const NAME: &str = crate::extension::PATTERN_LIST;
const CASE: &str = "pattern-list";
const C4: u8 = 60;
const E4: u8 = 64;
const G4: u8 = 67;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [NAME, crate::extension::STEP_SEQUENCER].map(str::to_owned);
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.control = Some(app);
    let result = check(&mut harness, script);
    (harness.editor.control.take().unwrap(), result)
}

/// The value of the cell `title`, logged.
fn cell(harness: &mut Harness, script: &Script, title: &str) -> Result<Value, String> {
    let output = control(harness)?.eval(script.cell(title)?, title)?;
    let value = serde_json::from_str(&output).unwrap_or(Value::String(output));
    control(harness)?.log.event(
        "e2e_cell",
        json!({"case": CASE, "title": title, "value": value}),
    )?;
    Ok(value)
}

/// The `+` drawn on the row of the track labeled `label`.
pub(super) fn plus(harness: &Harness, label: &str) -> Option<Rect> {
    let same_row = |a: &Rect, b: &Rect| (a.center().y - b.center().y).abs() < a.height() / 2.0;
    let labels = harness.text_rects(label);
    (harness.text_rects("+").into_iter())
        .find(|plus| (labels.iter()).any(|l| same_row(l, plus) && l.right() <= plus.left()))
}

/// The pitches of the pattern's Note Ons.
pub(super) fn pattern_notes(harness: &Harness, pattern: u64) -> Vec<u8> {
    let collection = &harness.editor.pattern_song.collection;
    let events = collection
        .pattern(pattern)
        .map_or(&[][..], |p| &p.events[..]);
    events
        .iter()
        .filter(|e| matches!(e.words[0] >> 28, 2 | 4) && (e.words[0] >> 20) & 15 == 9)
        .map(|e| ((e.words[0] >> 8) & 127) as u8)
        .collect()
}

/// Frames and timeline reads until the pattern's notes are `want`.
pub(super) fn wait_pattern(
    harness: &mut Harness,
    pattern: u64,
    want: &[u8],
    what: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.editor.refresh_timeline();
        listen(harness, 20)?;
        let notes = pattern_notes(harness, pattern);
        if notes == want {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("{what}: pattern {pattern} has {notes:?}"));
        }
    }
}

fn auditioning(harness: &Harness) -> Option<(u64, String)> {
    let audition = harness.editor.pattern_song.audition.as_ref()?;
    Some((audition.pattern, audition.clip_id.clone()))
}

/// Track 0's clips, which must be the audition clip alone, and its notes' pitches.
fn audition_clip(harness: &mut Harness, script: &Script) -> Result<Vec<u8>, String> {
    let clips = cell(harness, script, "track 0 clips")?;
    let (_, clip_id) = auditioning(harness).ok_or("Nothing is auditioned")?;
    match clips.as_array().map(Vec::as_slice) {
        Some([clip]) if clip["clipId"] == clip_id.as_str() => Ok((clip["notes"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|n| n["pitch"].as_f64().map(|p| p as u8))
            .collect()),
        _ => Err(format!(
            "Track 0 has {clips}, not the audition clip {clip_id}"
        )),
    }
}

/// The open step sequencer pane shows track 0's audition clip from measure 1.
fn shows_the_audition(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let (_, clip_id) = auditioning(harness).ok_or("Nothing is auditioned")?;
    let state = cell(harness, script, "step sequencer pane")?;
    let want = json!({"track0": true, "measure": 1, "clipId": clip_id});
    (state == want).then_some(()).ok_or(format!(
        "After + the step sequencer pane shows {state}, not {want}"
    ))
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    cell(harness, script, "clear track 0")?;
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    if !harness.in_tree(&Pane::Extension(NAME.into())) {
        return Err("No Pattern list in the dock".into());
    }
    for made in 1..=2 {
        cell(harness, script, "step sequencer pane on measure 3")?;
        harness.settle(DEFAULT);
        let at = plus(harness, "Track 0").ok_or("No + on the row of Track 0")?;
        harness.click(at.center(), PointerButton::Primary);
        let patterns = harness.editor.pattern_song.collection.patterns.len();
        if patterns != made {
            return Err(format!(
                "After {made} clicks on + there are {patterns} patterns"
            ));
        }
        shows_the_audition(harness, script)?;
    }
    let [first, second] = [0, 1].map(|i| harness.editor.pattern_song.collection.patterns[i].id);
    if auditioning(harness).map(|a| a.0) != Some(second) {
        return Err("+ did not audition the pattern it made".into());
    }
    for pattern in [first, second] {
        wait_pattern(harness, pattern, &[C4], "A pattern made with +")?;
    }
    cell(harness, script, "step sequencer pane on measure 3")?;
    harness.settle(DEFAULT);
    harness.click_text(&format!("Pattern {first}"), PointerButton::Primary)?;
    if auditioning(harness).map(|a| a.0) != Some(first) {
        return Err("A click did not audition the first pattern".into());
    }
    shows_the_audition(harness, script)?;
    let placed = cell(harness, script, "place E4")?;
    wait_pattern(harness, first, &[C4, E4], &format!("E4 placed ({placed})"))?;
    harness.click_text(&format!("Pattern {second}"), PointerButton::Primary)?;
    let other = audition_clip(harness, script)?;
    if auditioning(harness).map(|a| a.0) != Some(second) || other != [C4] {
        return Err(format!("The second pattern's audition holds {other:?}"));
    }
    cell(harness, script, "trace the plugin input")?;
    harness.click_text(&format!("Pattern {first}"), PointerButton::Primary)?;
    let back = audition_clip(harness, script)?;
    if back != [C4, E4] {
        return Err(format!("The first pattern came back as {back:?}"));
    }
    let deadline = Instant::now() + Duration::from_secs(12);
    let heard = loop {
        listen(harness, 100)?;
        let ons = cell(harness, script, "C4 note-ons")?;
        if ons.as_f64().is_some_and(|ons| ons >= 1.0) {
            break ons;
        }
        if Instant::now() >= deadline {
            return Err(format!("C4 reached the plugin {ons} times"));
        }
    };
    let added = cell(harness, script, "place G4")?;
    wait_pattern(
        harness,
        first,
        &[C4, E4, G4],
        &format!("G4 placed ({added})"),
    )?;
    let undone = cell(harness, script, "undo")?;
    wait_pattern(harness, first, &[C4, E4], &format!("G4 undone ({undone})"))?;
    let past = past_the_audition(harness, script, first)?;
    control(harness)?.log.event(
        "pattern_list_verified",
        json!({"patterns": [first, second], "c4_note_ons": heard, "past": past}),
    )
}

/// One undo more than the edits of the audition clip: logged, not asserted.
fn past_the_audition(harness: &mut Harness, script: &Script, first: u64) -> Result<Value, String> {
    let error = cell(harness, script, "undo past the audition")?;
    listen(harness, 200)?;
    harness.editor.refresh_timeline();
    let clips = cell(harness, script, "track 0 clips")?;
    let notes = pattern_notes(harness, first);
    let past = json!({"error": error, "clips": clips, "pattern": notes,
        "auditioning": auditioning(harness).map(|a| a.1)});
    control(harness)?
        .log
        .event("pattern_list_past_audition", past.clone())?;
    Ok(past)
}
