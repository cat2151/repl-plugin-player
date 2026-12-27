//! `--e2e pattern-flow`: the user's way with the Pattern Sequencer. The built-in
//! `show-pattern-song` opens it beside the Pattern list and the Song; `+ Init Saw` makes a
//! track whose C4 pattern loops, and three clicked cells join it; `+ Drum kit` makes another,
//! and a clicked cell joins that; a click brings the first pattern back; placed in the Song and
//! played, a clicked cell joins the pattern and both its clips. At each step the pane draws the
//! pattern's notes, and every note added reaches the instrument of the pattern's track.
//! Snippet content is the user's, so of the snippet only the panes it opens are asserted.
//! The test-owned cells are `tests/e2e/pattern-flow.js`.
use super::pattern_list_regression::plus;
use super::sequencer_regression::{click_cell, clip_pitches, notes, wait_notes, wait_until};
use super::song_regression::wheel;
use crate::gui::dock::{
    e2e_engine::{call, control, listen},
    file,
    harness::{DEFAULT, Harness},
};
use crate::{control::Control, e2e_script::Script, snippets::Library};
use eframe::egui::{Color32, PointerButton, Rect, epaint::Shape};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const CASE: &str = "pattern-flow";
const SNIPPET: &str = "show-pattern-song";
const NOTE: Color32 = Color32::from_rgb(166, 226, 46);
const C4: u8 = 60;
const D4: u8 = 62;
const E4: u8 = 64;
const G4: u8 = 67;
const A4: u8 = 69;
const STEP: u64 = pattern_song::MEASURE_TICKS / 16;
const LAYOUT: &str = r#"
[root]
column = [
  { height = 1, view = "builtin/pattern-list", instance = "patterns" },
  { height = 1, view = "builtin/song", instance = "song" },
]
"#;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    // The Pattern Sequencer is left to the snippet to open.
    let enabled = [crate::extension::PATTERN_LIST, crate::extension::SONG].map(str::to_owned);
    let mut harness = Harness::with_extensions(&enabled);
    // The two panes alone and of the whole width, so the snippet's Pattern Sequencer, opened
    // below one of them, shows a whole measure rather than a strip among the default panes.
    harness.editor.layout = match file::read(LAYOUT, &enabled) {
        Ok(layout) => layout,
        Err(error) => return (app, Err(error)),
    };
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let result = check(&mut harness, script);
    crate::script_ui::enable(false);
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

/// A pattern and the instrument instance of its track.
#[derive(Clone, Copy)]
struct Made {
    pattern: u64,
    instance: f64,
}

fn ons(harness: &mut Harness, script: &Script, made: Made, pitch: u8) -> Result<f64, String> {
    let args = json!({"instance": made.instance, "pitch": pitch});
    let ons = call(harness, script, "note-ons of", &args)?;
    Ok(ons.as_f64().unwrap_or(0.0))
}

/// Frames until the instrument of `made` has had more Note Ons of `pitch` than `before`.
fn heard(
    harness: &mut Harness,
    script: &Script,
    made: Made,
    pitch: u8,
    before: f64,
) -> Result<f64, String> {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        listen(harness, 100)?;
        let ons = ons(harness, script, made, pitch)?;
        if ons > before {
            return Ok(ons);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "{pitch} reached instance {} {ons} times",
                made.instance
            ));
        }
    }
}

fn shown_and_auditioned(harness: &Harness, pattern: u64, what: &str) -> Result<(), String> {
    let state = &harness.editor.pattern_song.state;
    let auditioned = state.audition.as_ref().map(|a| a.pattern);
    let shown = harness.editor.pattern_song.sequencers.shown;
    if auditioned != Some(pattern) || shown != Some(pattern) {
        return Err(format!(
            "{what}: {auditioned:?} auditioned and {shown:?} shown, not {pattern}"
        ));
    }
    Ok(())
}

/// The row name of each note cell the Pattern Sequencer draws, from left to right, equals the
/// pitch name of each note of `pattern` by its start. Every note here is one step long.
fn pane_shows(harness: &mut Harness, pattern: u64, what: &str) -> Result<Vec<String>, String> {
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    let mut want = notes(harness, pattern);
    want.sort_by_key(|n| n.1);
    let want: Vec<String> = want.iter().map(|n| step_sequencer::name(n.0)).collect();
    let rows: Vec<(String, Rect)> = (24..=108)
        .map(step_sequencer::name)
        .filter_map(|name| {
            let label = (harness.text_rects(&name).into_iter())
                .max_by(|a, b| a.left().total_cmp(&b.left()))?;
            Some((name, label))
        })
        .collect();
    let mut bands = note_cells(harness);
    bands.sort_by(|a, b| a.left().total_cmp(&b.left()));
    let drawn: Vec<String> = (bands.iter())
        .map(|band| {
            let on =
                |(_, label): &&(String, Rect)| (label.center().y - band.center().y).abs() < 6.0;
            rows.iter()
                .find(on)
                .map_or("?".into(), |(name, _)| name.clone())
        })
        .collect();
    if drawn != want {
        return Err(format!(
            "{what}: the pane draws {drawn:?}, the pattern holds {want:?}"
        ));
    }
    Ok(drawn)
}

fn note_cells(harness: &Harness) -> Vec<Rect> {
    fn find(shape: &Shape, found: &mut Vec<Rect>) {
        match shape {
            Shape::Rect(r) if r.fill == NOTE => found.push(r.rect),
            Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    (harness.shapes().iter()).for_each(|s| find(&s.shape, &mut found));
    found
}

/// One click on `button`: a new track, whose C4 pattern is shown, auditioned and heard.
fn container(harness: &mut Harness, script: &Script, button: &str) -> Result<Made, String> {
    let ids = |value: Value| -> Vec<Value> { value.as_array().cloned().unwrap_or_default() };
    let before = ids(cell(harness, script, "track ids")?);
    cell(harness, script, "trace the plugin input")?;
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    // The rows may push the buttons under them out of the Pattern list.
    let row = plus(harness, "Track 0").ok_or("No + on the row of Track 0")?;
    wheel(harness, row.center(), -400.0);
    harness.click_text(button, PointerButton::Primary)?;
    wheel(harness, row.center(), 800.0);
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
    let instance = call(harness, script, "instrument of", &json!({"track": track}))?;
    let instance = (instance.as_f64()).filter(|id| *id >= 0.0).ok_or(format!(
        "The new track {track} has the instrument {instance}"
    ))?;
    let collection = &harness.editor.pattern_song.state.collection;
    let pattern = (collection.patterns.iter())
        .find(|p| p.container == track_id)
        .map(|p| p.id)
        .ok_or(format!("{button} made no pattern on {track_id}"))?;
    shown_and_auditioned(harness, pattern, button)?;
    wait_notes(harness, pattern, &[(C4, 0, STEP)], button)?;
    let made = Made { pattern, instance };
    heard(harness, script, made, C4, 0.0)?;
    pane_shows(harness, pattern, button)?;
    Ok(made)
}

/// A click on the cell of `pitch` in the column `column` of measure 1 puts it into the
/// pattern of `made`, and it reaches the instrument.
fn add(
    harness: &mut Harness,
    script: &Script,
    made: Made,
    pitch: u8,
    column: u64,
) -> Result<f64, String> {
    let before = ons(harness, script, made, pitch)?;
    let name = step_sequencer::name(pitch);
    click_cell(harness, &name, 1, column as usize)?;
    let note = (pitch, (column - 1) * STEP, column * STEP);
    wait_until(harness, made.pattern, note, &format!("{name} clicked"))?;
    heard(harness, script, made, pitch, before)
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    cell(harness, script, "stop")?;
    let snippet = (Library::default().load()?.into_iter())
        .find(|snippet| snippet.group == "Built-in" && snippet.name == SNIPPET)
        .ok_or(format!("no built-in {SNIPPET}"))?;
    let request = crate::snippet_insert::insert(&mut String::new(), 0, &snippet);
    control(harness)?.run_request_result(&request)?;
    listen(harness, 100)?;
    let views = cell(harness, script, "open views")?;
    for view in [
        crate::extension::SONG,
        crate::extension::PATTERN_LIST,
        crate::extension::PATTERN_SEQUENCER,
    ] {
        if !(views.as_array().into_iter().flatten()).any(|v| v == view) {
            return Err(format!("{SNIPPET} left the panes {views}, without {view}"));
        }
    }

    let saw = container(harness, script, "+ Init Saw")?;
    let mut saw_ons = vec![];
    for (pitch, column) in [(E4, 5), (G4, 9), (A4, 13)] {
        saw_ons.push(add(harness, script, saw, pitch, column)?);
    }
    let four = [(C4, 0), (E4, 4), (G4, 8), (A4, 12)].map(|(p, s)| (p, s * STEP, (s + 1) * STEP));
    wait_notes(harness, saw.pattern, &four, "Three cells clicked")?;
    let saw_drawn = pane_shows(harness, saw.pattern, "Three cells clicked")?;

    let drums = container(harness, script, "+ Drum kit")?;
    let drum_ons = add(harness, script, drums, D4, 5)?;
    let drums_drawn = pane_shows(harness, drums.pattern, "A drum cell clicked")?;

    cell(harness, script, "trace the plugin input")?;
    let name = (harness
        .editor
        .pattern_song
        .state
        .collection
        .pattern(saw.pattern))
    .map(|p| p.name.clone())
    .ok_or("The first pattern is gone")?;
    let card = (harness.text_rects(&name).into_iter())
        .min_by(|a, b| a.left().total_cmp(&b.left()))
        .ok_or(format!("No card {name}"))?;
    harness.click(card.center(), PointerButton::Primary);
    shown_and_auditioned(harness, saw.pattern, "Back to the first pattern")?;
    let back_ons = heard(harness, script, saw, A4, 0.0)?;
    pane_shows(harness, saw.pattern, "Back to the first pattern")?;

    let song = while_the_song_plays(harness, script, saw)?;
    control(harness)?.log.event(
        "pattern_flow_verified",
        json!({"saw": saw.pattern, "saw_instance": saw.instance, "saw_note_ons": saw_ons,
            "saw_drawn": saw_drawn, "drums": drums.pattern, "drum_instance": drums.instance,
            "drum_d4_note_ons": drum_ons, "drums_drawn": drums_drawn,
            "back_a4_note_ons": back_ons, "song": song}),
    )
}

/// The pattern placed at measures 1 and 3 and the Song played: a click on D4 keeps the Song
/// playing, puts D4 into the pattern and both its clips, and D4 reaches the instrument.
fn while_the_song_plays(
    harness: &mut Harness,
    script: &Script,
    saw: Made,
) -> Result<Value, String> {
    let collection = &mut harness.editor.pattern_song.state.collection;
    if collection.lanes.is_empty() {
        collection.add_lane();
    }
    let lane = collection.lanes[0].id;
    for measure in [1, 3] {
        (collection.place(lane, measure, saw.pattern))
            .map_err(|e| format!("No placement: {e:?}"))?;
    }
    harness.editor.play_song(1);
    let clip_ids = |harness: &Harness| -> Vec<String> {
        let song = harness.editor.pattern_song.state.song.as_ref();
        song.map_or(Vec::new(), |s| {
            s.clips.iter().map(|c| c.id.clone()).collect()
        })
    };
    let clips = clip_ids(harness);
    if clips.len() != 2 || cell(harness, script, "playing")? != true {
        return Err(format!(
            "The Song wrote the clips {clips:?} and is not playing"
        ));
    }
    let d4_ons = add(harness, script, saw, D4, 3)?;
    let drawn = pane_shows(harness, saw.pattern, "D4 clicked while the Song plays")?;
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.editor.refresh_timeline();
        listen(harness, 20)?;
        if harness.editor.pattern_song.state.song.is_none() || clip_ids(harness) != clips {
            return Err("The click took the Song off the timeline".into());
        }
        let pitches = clip_pitches(harness, &clips);
        if pitches.iter().all(|p| p.contains(&D4)) {
            return Ok(
                json!({"clips": clips, "pitches": pitches, "d4_note_ons": d4_ons,
                "drawn": drawn}),
            );
        }
        if Instant::now() >= deadline {
            return Err(format!("The Song clips hold {pitches:?}"));
        }
    }
}
