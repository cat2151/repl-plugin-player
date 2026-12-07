//! `--e2e cat-smf-editor-source`: cat-smf-editor's export (`tests/fixtures/`) loaded fills the
//! Pattern list and the Song with its two patterns and the Song's three placements, its Scene
//! expanded, while the timeline keeps the exported clip and the bundled SMF stays current.
//! Its Scene's card in the Pattern list loops the Scene alone, and the Pattern list's keys
//! move from it to the last pattern and back. The Song's `▶` writes the three placements where the export sounded them, in place of that
//! clip. The export with its clip edited, saved and loaded, fails the load with the stale
//! message and leaves no pattern.
//! The test-owned cells are `tests/e2e/cat-smf-editor-source.js`.
use super::song_regression::{beside, press_play};
use crate::gui::clip_panes::event_list_regression::keys::press;
use crate::gui::dock::{
    e2e_engine::{call, control},
    harness::{Harness, DEFAULT},
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::PointerButton;
use pattern_song::MEASURE_TICKS;
use serde_json::{json, Value};

const CASE: &str = "cat-smf-editor-source";
const TRACK: &str = "cat-smf-editor:track:1";

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [crate::extension::PATTERN_LIST, crate::extension::SONG].map(str::to_owned);
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let stale = std::env::temp_dir().join(format!("repl-e2e-{CASE}-{}.uapmdz", std::process::id()));
    let result = check(&mut harness, script, &stale.to_string_lossy());
    let _ = std::fs::remove_file(&stale);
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

/// `[(trackId, clipId, positionSamples)]` of the timeline's MIDI clips.
fn midi_clips(
    harness: &mut Harness,
    script: &Script,
) -> Result<Vec<(String, String, u64)>, String> {
    let clips = cell(harness, script, "midi clips")?;
    let field = |c: &Value, key: &str| c[key].as_str().map(str::to_owned);
    (clips.as_array().ok_or(format!("No clips: {clips}"))?.iter())
        .map(|c| {
            Some((
                field(c, "trackId")?,
                field(c, "clipId")?,
                c["positionSamples"].as_f64()? as u64,
            ))
        })
        .collect::<Option<_>>()
        .ok_or(format!("Bad clips: {clips}"))
}

/// A pattern's name, container and Note On pitches.
type PatternShape = (String, String, Vec<u32>);
/// A placement's pattern name, lane index and measure.
type PlacementShape = (String, usize, u32);

fn restored(harness: &Harness) -> (Vec<PatternShape>, Vec<PlacementShape>) {
    let c = &harness.editor.pattern_song.state.collection;
    let patterns = (c.patterns.iter())
        .map(|p| {
            let ons = (p.events.iter())
                .filter(|e| (e.words[0] >> 20) & 15 == 9)
                .map(|e| (e.words[0] >> 8) & 127)
                .collect();
            (p.name.clone(), p.container.clone(), ons)
        })
        .collect();
    let placements = (c.placements.iter())
        .map(|p| {
            let name = c
                .pattern(p.pattern)
                .map_or(String::new(), |p| p.name.clone());
            let lane = c
                .lanes
                .iter()
                .position(|l| l.id == p.lane)
                .unwrap_or(usize::MAX);
            (name, lane, p.measure)
        })
        .collect();
    (patterns, placements)
}

fn tempo_and_rate(harness: &mut Harness, script: &Script) -> Result<(f64, f64), String> {
    let rate = cell(harness, script, "tempo and rate")?;
    match (rate[0].as_f64(), rate[1].as_f64()) {
        (Some(tempo), Some(rate)) => Ok((tempo, rate)),
        _ => Err(format!("No tempo and rate: {rate}")),
    }
}

/// The Scene is restored with its two cells. A click on its card loops it alone in place of
/// the exported clip; with the Pattern list focused, `K` auditions the last pattern before it
/// and `J` comes back to it.
fn scene(harness: &mut Harness, script: &Script, exported: &str) -> Result<(), String> {
    let c = &harness.editor.pattern_song.state.collection;
    let ids: Vec<u64> = c.patterns.iter().map(|p| p.id).collect();
    let shape: Vec<_> = (c.scenes.iter())
        .map(|s| {
            let cells: Vec<_> = (s.cells.iter())
                .map(|c| (c.pattern, c.lane, c.measure, c.disabled))
                .collect();
            (s.name.clone(), s.measures, cells)
        })
        .collect();
    let [first, second] = ids[..] else {
        return Err(format!("The load restored the patterns {ids:?}"));
    };
    let want = [(
        "A".to_owned(),
        2,
        vec![(first, 0, 0, false), (second, 1, 1, false)],
    )];
    if shape != want {
        return Err(format!("The load restored the Scenes {shape:?}"));
    }
    let id = c.scenes[0].id;

    let card = beside(harness, "Scene", "A")?;
    harness.click(card.center(), PointerButton::Primary);
    let (tempo, rate) = tempo_and_rate(harness, script)?;
    let mut clips = midi_clips(harness, script)?;
    clips.sort_by_key(|c| c.2);
    let at: Vec<(&str, u64)> = clips.iter().map(|c| (c.0.as_str(), c.2)).collect();
    let want: Vec<(&str, u64)> = (0..2)
        .map(|m| (TRACK, pattern_song::samples(m * MEASURE_TICKS, tempo, rate)))
        .collect();
    let state = &harness.editor.pattern_song.state;
    let written = state.song.as_ref().and_then(|s| s.scene);
    if at != want || clips.iter().any(|c| c.1 == exported) {
        return Err(format!("The Scene's card left {clips:?}, not at {want:?}"));
    }
    if written != Some(id) || state.audition.is_some() {
        return Err(format!("The Scene's card wrote the Scene {written:?}"));
    }

    press(harness, "K")?;
    let state = &harness.editor.pattern_song.state;
    let auditioned = state.audition.as_ref().map(|a| a.pattern);
    if auditioned != Some(second) {
        return Err(format!("K from the Scene auditioned {auditioned:?}"));
    }
    press(harness, "J")?;
    let state = &harness.editor.pattern_song.state;
    let written = state.song.as_ref().and_then(|s| s.scene);
    if written != Some(id) || state.audition.is_some() {
        return Err(format!(
            "J from the last pattern wrote the Scene {written:?}"
        ));
    }
    control(harness)?.log.event(
        "cat_smf_editor_scene_verified",
        json!({"scene": at, "cells": shape[0].2.len()}),
    )
}

fn check(harness: &mut Harness, script: &Script, stale: &str) -> Result<(), String> {
    harness.settle(DEFAULT);
    cell(harness, script, "load")?;
    harness.settle(DEFAULT);
    let (patterns, placements) = restored(harness);
    let expected = (
        vec![
            ("Pattern 1".to_owned(), TRACK.to_owned(), vec![48]),
            ("Pattern 2".to_owned(), TRACK.to_owned(), vec![55]),
        ],
        vec![
            ("Pattern 1".to_owned(), 0, 1),
            ("Pattern 2".to_owned(), 1, 2),
            ("Pattern 2".to_owned(), 2, 3),
        ],
    );
    if (&patterns, &placements) != (&expected.0, &expected.1) {
        return Err(format!(
            "The load restored {patterns:?} placed {placements:?}"
        ));
    }
    let exported = midi_clips(harness, script)?;
    if exported.len() != 1 || exported[0].0 != TRACK {
        return Err(format!("The load left the clips {exported:?}"));
    }
    let status = cell(harness, script, "source")?;
    if status != "current" {
        return Err(format!("The restored project is {status}"));
    }
    scene(harness, script, &exported[0].1)?;

    let written = press_play(harness)?;
    let (tempo, rate) = tempo_and_rate(harness, script)?;
    let mut clips = midi_clips(harness, script)?;
    clips.sort_by_key(|c| c.2);
    let at: Vec<(&str, u64)> = clips.iter().map(|c| (c.0.as_str(), c.2)).collect();
    let want: Vec<(&str, u64)> = (0..3)
        .map(|m| (TRACK, pattern_song::samples(m * MEASURE_TICKS, tempo, rate)))
        .collect();
    if written != 3 || at != want || clips.iter().any(|c| c.1 == exported[0].1) {
        return Err(format!(
            "▶ wrote {written} clips; the timeline has {clips:?}, not at {want:?}"
        ));
    }

    let args = json!({"stalePath": stale});
    call(harness, script, "save edited", &args)?;
    let error = call(harness, script, "load edited", &args)?;
    harness.settle(DEFAULT);
    let message = crate::i18n::t("pattern_song_source_stale");
    let left = harness.editor.pattern_song.state.collection.patterns.len();
    if !error.as_str().is_some_and(|e| e.contains(message)) || left != 0 {
        return Err(format!(
            "The edited export loaded with {error} and {left} patterns"
        ));
    }
    control(harness)?.log.event(
        "cat_smf_editor_source_verified",
        json!({"patterns": patterns.len(), "placements": placements.len(), "song": at,
            "stale": error}),
    )
}
