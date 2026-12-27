//! `--e2e pattern-sequencer`: the Pattern list beside a Pattern Sequencer, with a clip of its
//! own at the head of track 0. `+` on track 0 makes a pattern, given a second measure as a
//! cat-smf-editor project's pattern has. With the transport stopped, a click on a cell of
//! either measure auditions the pattern and puts the note into it, which reaches the
//! instrument; a second click takes it out and leaves no note held. `Ctrl+Z` takes back one
//! click, and one drag. Once undoing has ended the audition, a click auditions again, and
//! `Shift+Space` and `Space` stop and play it. While
//! the Song plays the pattern twice, a click keeps the Song playing and puts the note into the
//! pattern and both its clips. The clip at the head of track 0 never changes.
//! The test-owned cells are `tests/e2e/pattern-sequencer.js`.
use super::pattern_list_regression::{pattern_notes, plus, wait_pattern};
use crate::gui::dock::{
    e2e_engine::{call, control, listen},
    file,
    harness::{DEFAULT, Harness},
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{PointerButton, Pos2, Rect};
use pattern_song::{Meter, clip_events, sequencer};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const CASE: &str = "pattern-sequencer";
const C4: u8 = 60;
const D4: u8 = 62;
const E4: u8 = 64;
const G4: u8 = 67;
const A4: u8 = 69;
const STEP: u64 = pattern_song::MEASURE_TICKS / 16;
const LAYOUT: &str = r#"
[root]
row = [
  { width = 1, view = "builtin/pattern-list", instance = "patterns" },
  { width = 3, view = "builtin/pattern-sequencer", instance = "sequencer" },
]
"#;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [
        crate::extension::PATTERN_LIST,
        crate::extension::PATTERN_SEQUENCER,
    ]
    .map(str::to_owned);
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.layout = match file::read(LAYOUT, &enabled) {
        Ok(layout) => layout,
        Err(error) => return (app, Err(error)),
    };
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

/// The cell of the row `name` in the column numbered `column` of the measure `measure`.
pub(super) fn cell_at(
    harness: &Harness,
    name: &str,
    measure: usize,
    column: usize,
) -> Result<Pos2, String> {
    // The row names are the only texts at the grid's left; the Pattern list is left of them.
    let row = (harness.text_rects(name).into_iter())
        .max_by(|a, b| a.left().total_cmp(&b.left()))
        .ok_or(format!("No row {name}"))?;
    let mut columns: Vec<Rect> = (harness.text_rects(&column.to_string()).into_iter())
        .filter(|at| at.left() > row.right() && at.bottom() < row.top())
        .collect();
    // The column numbers are the lowest of them; a pane above, as the Song, has its own.
    let lowest = columns.iter().map(|at| at.top()).fold(f32::MIN, f32::max);
    columns.retain(|at| at.top() > lowest - 2.0);
    columns.sort_by(|a, b| a.left().total_cmp(&b.left()));
    let at = columns
        .get(measure - 1)
        .ok_or(format!("No column {column} of measure {measure}"))?;
    Ok(Pos2::new(at.center().x, row.center().y))
}

pub(super) fn click_cell(
    harness: &mut Harness,
    name: &str,
    measure: usize,
    column: usize,
) -> Result<(), String> {
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    let at = cell_at(harness, name, measure, column)?;
    harness.click(at, PointerButton::Primary);
    Ok(())
}

fn press(harness: &mut Harness, text: &str) {
    let event = |pressed| crate::keybinds::key_event(text, pressed).expect("a key of keybinds");
    let mut down = vec![event(true)];
    if text.ends_with("Space") {
        down.push(eframe::egui::Event::Text(" ".into()));
    }
    harness.frame(DEFAULT, down);
    harness.frame(DEFAULT, vec![event(false)]);
    harness.settle(DEFAULT);
}

/// `(pitch, start, end)` of each note of `pattern`.
pub(super) fn notes(harness: &Harness, pattern: u64) -> Vec<(u8, u64, u64)> {
    let collection = &harness.editor.pattern_song.state.collection;
    let events = collection
        .pattern(pattern)
        .map_or(&[][..], |p| &p.events[..]);
    let notes = step_sequencer::notes(&sequencer::events(events));
    notes.iter().map(|n| (n.pitch, n.start, n.end)).collect()
}

/// Frames and timeline reads until the pattern's notes are `want`.
pub(super) fn wait_notes(
    harness: &mut Harness,
    pattern: u64,
    want: &[(u8, u64, u64)],
    what: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.editor.refresh_timeline();
        listen(harness, 20)?;
        if notes(harness, pattern) == want {
            return Ok(());
        }
        if Instant::now() >= deadline {
            let notes = notes(harness, pattern);
            return Err(format!(
                "{what}: pattern {pattern} has {notes:?}, not {want:?}"
            ));
        }
    }
}

/// Frames until the instrument has had more Note Ons of `pitch` than `before`.
fn heard(harness: &mut Harness, script: &Script, pitch: u8, before: f64) -> Result<f64, String> {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        listen(harness, 100)?;
        let ons = call(harness, script, "note-ons of", &json!({"pitch": pitch}))?;
        let ons = ons.as_f64().unwrap_or(0.0);
        if ons > before {
            return Ok(ons);
        }
        if Instant::now() >= deadline {
            return Err(format!("{pitch} reached the instrument {ons} times"));
        }
    }
}

fn ons(harness: &mut Harness, script: &Script, pitch: u8) -> Result<f64, String> {
    let ons = call(harness, script, "note-ons of", &json!({"pitch": pitch}))?;
    Ok(ons.as_f64().unwrap_or(0.0))
}

fn playing(harness: &mut Harness, script: &Script) -> Result<bool, String> {
    Ok(cell(harness, script, "playing")? == true)
}

fn auditioning(harness: &Harness) -> Option<u64> {
    (harness.editor.pattern_song.state.audition.as_ref()).map(|a| a.pattern)
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    cell(harness, script, "clear track 0")?;
    let head = cell(harness, script, "a clip at the head of track 0")?;
    let head_notes =
        |harness: &mut Harness| call(harness, script, "notes of", &json!({"clipId": head}));
    let head_before = head_notes(harness)?;
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    let at = plus(harness, "Track 0").ok_or("No + on the row of Track 0")?;
    harness.click(at.center(), PointerButton::Primary);
    let collection = &mut harness.editor.pattern_song.state.collection;
    let made = collection.patterns.last_mut().ok_or("+ made no pattern")?;
    made.meters.push(Meter::FOUR_FOUR);
    let (pattern, name) = (made.id, made.name.clone());
    // Auditioned again at its two measures.
    let card = (harness.text_rects(&name).into_iter())
        .min_by(|a, b| a.left().total_cmp(&b.left()))
        .ok_or(format!("No card {name}"))?;
    harness.click(card.center(), PointerButton::Primary);
    if auditioning(harness) != Some(pattern)
        || harness.editor.pattern_song.sequencers.shown != Some(pattern)
    {
        return Err(format!("{name} is not auditioned and shown"));
    }
    wait_pattern(harness, pattern, &[C4], "The pattern made with +")?;
    let c4 = (C4, 0, STEP);

    // Stopped: a click auditions the pattern and the note sounds.
    cell(harness, script, "trace the plugin input")?;
    click_cell(harness, "E4", 1, 5)?;
    let e4 = (E4, 4 * STEP, 5 * STEP);
    wait_notes(harness, pattern, &[c4, e4], "E4 clicked while stopped")?;
    if !playing(harness, script)? || auditioning(harness) != Some(pattern) {
        return Err("A click while stopped did not audition the pattern".into());
    }
    let e4_ons = heard(harness, script, E4, 0.0)?;
    // A second click takes it out, and nothing is left held.
    click_cell(harness, "E4", 1, 5)?;
    wait_notes(harness, pattern, &[c4], "E4 clicked again")?;
    listen(harness, 500)?;
    let held = call(harness, script, "held", &json!({"pitch": E4}))?;
    if held.as_f64() != Some(0.0) {
        return Err(format!("{held} E4 still held after it was taken out"));
    }
    // The second measure.
    let before = ons(harness, script, E4)?;
    click_cell(harness, "E4", 2, 5)?;
    let late = (E4, 20 * STEP, 21 * STEP);
    wait_notes(harness, pattern, &[c4, late], "E4 clicked in measure 2")?;
    let late_ons = heard(harness, script, E4, before)?;
    press(harness, "Ctrl+Z");
    wait_notes(harness, pattern, &[c4], "Ctrl+Z after measure 2")?;
    // One drag is one edit.
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    let (from, to) = (
        cell_at(harness, "G4", 1, 9)?,
        cell_at(harness, "G4", 1, 11)?,
    );
    harness.drag(from, to);
    let g4 = (G4, 8 * STEP, 11 * STEP);
    wait_notes(harness, pattern, &[c4, g4], "G4 drawn")?;
    press(harness, "Ctrl+Z");
    wait_notes(harness, pattern, &[c4], "Ctrl+Z after the drag")?;
    let undone = undo_the_audition(harness)?;
    click_cell(harness, "D4", 1, 13)?;
    let d4 = (D4, 12 * STEP, 13 * STEP);
    wait_until(
        harness,
        pattern,
        d4,
        "D4 clicked after the audition was undone",
    )?;
    if auditioning(harness) != Some(pattern) || !playing(harness, script)? {
        return Err("A click after the audition was undone did not audition again".into());
    }
    for (key, want) in [("Shift+Space", false), ("Space", true)] {
        press(harness, key);
        if playing(harness, script)? != want {
            return Err(format!("{key} left the transport playing: {}", !want));
        }
    }
    let song = while_the_song_plays(harness, pattern)?;
    let head_after = head_notes(harness)?;
    if head_after != head_before {
        return Err(format!(
            "The clip at the head of track 0 became {head_after}, not {head_before}"
        ));
    }
    control(harness)?.log.event(
        "pattern_sequencer_verified",
        json!({"pattern": pattern, "e4_note_ons": e4_ons, "late_note_ons": late_ons,
            "undos_to_end_the_audition": undone, "song": song, "head": head_after}),
    )
}

/// Frames and timeline reads until the pattern holds `note`.
pub(super) fn wait_until(
    harness: &mut Harness,
    pattern: u64,
    note: (u8, u64, u64),
    what: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.editor.refresh_timeline();
        listen(harness, 20)?;
        if notes(harness, pattern).contains(&note) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            let notes = notes(harness, pattern);
            return Err(format!("{what}: pattern {pattern} has {notes:?}"));
        }
    }
}

/// `Ctrl+Z` in the pane until the audition clip is undone; how many it took.
fn undo_the_audition(harness: &mut Harness) -> Result<usize, String> {
    for presses in 1..=8 {
        press(harness, "Ctrl+Z");
        listen(harness, 50)?;
        harness.editor.refresh_timeline();
        if auditioning(harness).is_none() {
            return Ok(presses);
        }
    }
    Err("8 Ctrl+Z did not end the audition".into())
}

/// The pattern placed at measures 1 and 3 and the Song played: a click on A4 keeps the Song
/// playing and puts A4 into the pattern and both its clips.
fn while_the_song_plays(harness: &mut Harness, pattern: u64) -> Result<Value, String> {
    let collection = &mut harness.editor.pattern_song.state.collection;
    if collection.lanes.is_empty() {
        collection.add_lane();
    }
    let lane = collection.lanes[0].id;
    for measure in [1, 3] {
        (collection.place(lane, measure, pattern)).map_err(|e| format!("No placement: {e:?}"))?;
    }
    harness.editor.play_song(1);
    let clip_ids = |harness: &Harness| -> Vec<String> {
        let song = harness.editor.pattern_song.state.song.as_ref();
        song.map_or(Vec::new(), |s| {
            s.clips.iter().map(|c| c.id.clone()).collect()
        })
    };
    let clips = clip_ids(harness);
    if clips.len() != 2 {
        return Err(format!("The Song wrote the clips {clips:?}"));
    }
    click_cell(harness, "A4", 1, 3)?;
    let a4 = (A4, 2 * STEP, 3 * STEP);
    wait_until(harness, pattern, a4, "A4 clicked while the Song plays")?;
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.editor.refresh_timeline();
        listen(harness, 20)?;
        let with_a4 = clip_pitches(harness, &clips)
            .iter()
            .filter(|p| p.contains(&A4))
            .count();
        if harness.editor.pattern_song.state.song.is_none() || clip_ids(harness) != clips {
            return Err("The click took the Song off the timeline".into());
        }
        if with_a4 == clips.len() {
            return Ok(
                json!({"clips": clips, "pitches": clip_pitches(harness, &clips),
                "pattern": pattern_notes(harness, pattern)}),
            );
        }
        if Instant::now() >= deadline {
            let pitches = clip_pitches(harness, &clips);
            return Err(format!("The Song clips hold {pitches:?}"));
        }
    }
}

/// The pitches of each clip of `ids`, read from the last timeline read.
pub(super) fn clip_pitches(harness: &Harness, ids: &[String]) -> Vec<Vec<u8>> {
    let Some(snapshot) = &harness.editor.timeline else {
        return Vec::new();
    };
    (ids.iter())
        .map(|id| {
            let events = (snapshot.heavy.clips.get(id)).map_or(Vec::new(), |data| {
                sequencer::events(&clip_events(&data.midi))
            });
            step_sequencer::notes(&events)
                .iter()
                .map(|n| n.pitch)
                .collect()
        })
        .collect()
}
