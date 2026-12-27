//! `--e2e pattern-list`: the user's way through the Pattern list pane. `+` on track 0 twice
//! makes two patterns holding C4, each shown in the open step sequencer pane; a click
//! auditions the first and shows it there too, the step sequencer places E4 in its clip, a click on the second and
//! one on the first again loop C4 and E4 from the pattern, and the plugin hears C4; a placed
//! G4 is taken back into the pattern and its undo takes it out. One click on `+ Init Saw` and
//! one on `+ Drum kit` each add a track with a pattern that sounds C4 on the new track's
//! instrument; the drum kit's, pressed while the Song plays, stops the Song and is heard at
//! the master output. A third container shows `×` once its pattern is deleted (taken away
//! while it holds a clip), and its `×` removes the track.
//! The test-owned cells are `tests/e2e/pattern-list.js`.
use super::song_regression::wheel;
use crate::gui::dock::{
    Pane,
    e2e_engine::{call, control, listen},
    harness::{DEFAULT, Harness},
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{self, PointerButton, Rect};
use repl_extension_api::pattern_song as api;
use serde_json::{Value, json};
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
    on_row(harness, label, "+")
}

/// The `button` drawn on the row of the track labeled `label`, right of the label.
fn on_row(harness: &Harness, label: &str, button: &str) -> Option<Rect> {
    let same_row = |a: &Rect, b: &Rect| (a.center().y - b.center().y).abs() < a.height() / 2.0;
    let labels = harness.text_rects(label);
    (harness.text_rects(button).into_iter())
        .find(|at| (labels.iter()).any(|l| same_row(l, at) && l.right() <= at.left()))
}

/// The pitches of the pattern's Note Ons.
pub(super) fn pattern_notes(harness: &Harness, pattern: u64) -> Vec<u8> {
    let collection = &harness.editor.pattern_song.state.collection;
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
    let audition = harness.editor.pattern_song.state.audition.as_ref()?;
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
        let patterns = harness.editor.pattern_song.state.collection.patterns.len();
        if patterns != made {
            return Err(format!(
                "After {made} clicks on + there are {patterns} patterns"
            ));
        }
        shows_the_audition(harness, script)?;
    }
    let [first, second] =
        [0, 1].map(|i| harness.editor.pattern_song.state.collection.patterns[i].id);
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
    let init_saw = container(harness, script, "+ Init Saw")?;
    let drum_kit = drum_kit_container(harness, script, first)?;
    let removed = empty_container(harness, script)?;
    control(harness)?.log.event(
        "pattern_list_verified",
        json!({"patterns": [first, second], "c4_note_ons": heard, "past": past,
            "init_saw": init_saw, "drum_kit": drum_kit, "removed": removed}),
    )
}

/// Frames after a timeline read, so the rows show the timeline's clips.
fn reread(harness: &mut Harness) {
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
}

/// A new container holds the pattern it was made with and has no `×`. Once that pattern is
/// deleted it has `×`, which a clip on it takes away; its `×`
/// removes the track, and the rows with patterns never show one. The other tracks keep their
/// instruments and clips, and the Song keeps its placements.
fn empty_container(harness: &mut Harness, script: &Script) -> Result<Value, String> {
    let ids = |value: &Value| -> Vec<String> {
        (value.as_array().into_iter().flatten())
            .filter_map(|track| track[0].as_str().map(str::to_owned))
            .collect()
    };
    let old = ids(&cell(harness, script, "instruments")?);
    let row = harness.text("Track 0").ok_or("No row of Track 0")?.center();
    let mut shown = crosses(harness, &old)?;
    wheel(harness, row, -400.0);
    harness.click_text("+ Init Saw", PointerButton::Primary)?;
    reread(harness);
    wheel(harness, row, -400.0);
    let new = ids(&cell(harness, script, "instruments")?);
    let ([.., track_id], true) = (&new[..], new.len() == old.len() + 1) else {
        return Err(format!("+ Init Saw made the tracks {old:?} into {new:?}"));
    };
    let (track, track_id) = (old.len(), track_id.clone());
    let label = format!("Track {track}");
    plus(harness, &label).ok_or(format!("No row {label}"))?;
    if on_row(harness, &label, "×").is_some() {
        return Err(format!(
            "{label} holds the pattern it was made with and shows ×"
        ));
    }
    let collection = &harness.editor.pattern_song.state.collection;
    let made = (collection.patterns.iter())
        .find(|p| p.container == track_id)
        .map(|p| p.id)
        .ok_or(format!("+ Init Saw made no pattern on {track_id}"))?;
    let delete = api::Action::DeletePattern(made);
    (harness.editor).pattern_song_action(&egui::Context::default(), delete);
    reread(harness);
    wheel(harness, row, -400.0);
    let scrolled = crosses(harness, &new)?;
    if !scrolled.contains(&label) {
        return Err(format!("The empty {label} has no ×; × is on {scrolled:?}"));
    }
    shown.extend(scrolled);
    let args = json!({"trackId": track_id});
    call(harness, script, "put a clip on", &args)?;
    reread(harness);
    if on_row(harness, &label, "×").is_some() {
        return Err(format!("{label} holds a clip and shows ×"));
    }
    call(harness, script, "clear the clips of", &args)?;
    reread(harness);
    let at = on_row(harness, &label, "×").ok_or(format!("{label} without its clip has no ×"))?;
    let placements = song_placements(harness);
    // The other tracks just before `×`: the audition of the made pattern took the clip of the
    // pattern auditioned before it away.
    let mut before = cell(harness, script, "instruments")?;
    (before.as_array_mut()).and_then(|tracks| tracks.pop());
    harness.click(at.center(), PointerButton::Primary);
    reread(harness);
    let left = cell(harness, script, "instruments")?;
    if left != before {
        return Err(format!(
            "The × of {label} left the instruments {left}, not {before}"
        ));
    }
    if on_row(harness, &label, "+").is_some() {
        return Err(format!("The row {label} is drawn after its ×"));
    }
    if song_placements(harness) != placements {
        return Err("The × changed the Song's placements".into());
    }
    wheel(harness, row, 800.0);
    shown.sort();
    shown.dedup();
    Ok(json!({"track": track, "trackId": track_id, "crosses": shown}))
}

/// The rows of the tracks `ids` drawn with `×`; none of them holds a pattern.
fn crosses(harness: &Harness, ids: &[String]) -> Result<Vec<String>, String> {
    let patterns = &harness.editor.pattern_song.state.collection.patterns;
    let mut shown = vec![];
    for (track, track_id) in ids.iter().enumerate() {
        let label = format!("Track {track}");
        if on_row(harness, &label, "×").is_none() {
            continue;
        }
        if patterns.iter().any(|p| &p.container == track_id) {
            return Err(format!("{label} holds a pattern and shows ×"));
        }
        shown.push(label);
    }
    Ok(shown)
}

/// Each placement of the Song as (lane, measure, pattern).
fn song_placements(harness: &Harness) -> Vec<(u64, u32, u64)> {
    let collection = &harness.editor.pattern_song.state.collection;
    (collection.placements.iter())
        .map(|p| (p.lane, p.measure, p.pattern))
        .collect()
}

/// One click on `button` adds a track drawn as a new row and makes a pattern on it, whose
/// audition reaches the new track's instrument as C4.
fn container(harness: &mut Harness, script: &Script, button: &str) -> Result<Value, String> {
    let ids = |value: Value| -> Vec<Value> { value.as_array().cloned().unwrap_or_default() };
    let before = ids(cell(harness, script, "track ids")?);
    let patterns = harness.editor.pattern_song.state.collection.patterns.len();
    // The rows may push the buttons under them out of the pane.
    let row = harness.text("Track 0").ok_or("No row of Track 0")?.center();
    wheel(harness, row, -400.0);
    cell(harness, script, "trace the plugin input")?;
    harness.click_text(button, PointerButton::Primary)?;
    wheel(harness, row, -400.0);
    let after = ids(cell(harness, script, "track ids")?);
    let added: Vec<_> = (after.iter().enumerate())
        .filter(|(_, id)| !before.contains(id))
        .collect();
    let [(track, track_id)] = added[..] else {
        return Err(format!(
            "{button} made the tracks {before:?} into {after:?}"
        ));
    };
    let track_id = track_id.as_str().unwrap_or_default().to_owned();
    let label = format!("Track {track}");
    plus(harness, &label).ok_or(format!("No + on the new row {label}"))?;
    let instance = call(harness, script, "instrument of", &json!({"track": track}))?;
    if instance.as_f64().is_none_or(|id| id < 0.0) {
        return Err(format!(
            "The new track {track} has the instrument {instance}"
        ));
    }
    let collection = &harness.editor.pattern_song.state.collection;
    let made = collection.patterns.last().map(|p| p.id);
    if collection.patterns.len() != patterns + 1
        || collection
            .patterns
            .last()
            .is_none_or(|p| p.container != track_id)
    {
        return Err(format!("{button} made no pattern on {track_id}"));
    }
    if auditioning(harness).map(|a| a.0) != made {
        return Err(format!("{button} did not audition the pattern it made"));
    }
    let deadline = Instant::now() + Duration::from_secs(12);
    let ons = &json!({"instance": instance});
    loop {
        listen(harness, 100)?;
        let heard = call(harness, script, "C4 note-ons of", ons)?;
        if heard.as_f64().is_some_and(|n| n >= 1.0) {
            // Back to the top, where the next container finds the row of Track 0.
            wheel(harness, row, 800.0);
            return Ok(
                json!({"track": track, "trackId": track_id, "instance": instance,
                "c4_note_ons": heard}),
            );
        }
        if Instant::now() >= deadline {
            return Err(format!("C4 reached the {button} of {label} {heard} times"));
        }
    }
}

/// `+ Drum kit`, pressed while the Song plays `first` on track 0, stops the Song and makes a
/// container whose pattern is heard at the master output.
fn drum_kit_container(harness: &mut Harness, script: &Script, first: u64) -> Result<Value, String> {
    let collection = &mut harness.editor.pattern_song.state.collection;
    if collection.lanes.is_empty() {
        collection.add_lane();
    }
    let lane = collection.lanes[0].id;
    (collection.place(lane, 1, first)).map_err(|e| format!("No placement of {first}: {e:?}"))?;
    harness.editor.play_song(1);
    if harness.editor.pattern_song.state.song.is_none() {
        return Err("The Song did not play".into());
    }
    let mut made = container(harness, script, "+ Drum kit")?;
    let left = cell(harness, script, "track 0 clips")?;
    if harness.editor.pattern_song.state.song.is_some() || left != json!([]) {
        return Err(format!(
            "+ Drum kit left the Song playing, track 0 holding {left}"
        ));
    }
    let peak = call(
        harness,
        script,
        "master peak of",
        &json!({"track": made["track"]}),
    )?;
    if peak.as_f64().is_none_or(|peak| peak <= 1e-3) {
        return Err(format!("The drum kit's pattern peaks at {peak}"));
    }
    made["peak"] = peak;
    Ok(made)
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
