//! `--e2e arpeggiator-visualizers`: while the built-in `try-arpeggiator`, and then
//! `try-arpeggiator-realtime`, plays, a Note Flow on its track draws a row for each pitch of
//! its notes, an Oscilloscope on its instrument's
//! output triggers on the pitches that instrument receives, and a Spectrum on the same
//! output is not silent. The test-owned cells are `tests/e2e/arpeggiator-visualizers.js`.
use super::arpeggiator_regression::select_snippet;
use crate::gui::dock::{
    Pane,
    e2e_engine::{call, control, listen},
    file,
    harness::{DEFAULT, Harness},
};
use crate::{control::Control, e2e_script::Script, graph_scopes::Input};
use eframe::egui::{self, Color32, Rect, Shape, epaint::ColorMode};
use repl_extension_api::audio::{Direction, Endpoint};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

const NOTE_FLOW: &str = "builtin/note-flow";
const SCOPE: &str = "builtin/scope";
const SPECTRUM: &str = "builtin/spectrum";
const INSTANCE: &str = "arp";

const LAYOUT: &str = r#"
[root]
column = [
  { height = 2, row = [
    { width = 1, view = "builtin/note-flow", instance = "arp" },
    { width = 1, view = "builtin/scope", instance = "arp" },
    { width = 1, view = "builtin/spectrum", instance = "arp" },
  ] },
  { height = 1, tabs = [
    { view = "editor", active = true },
    { view = "console" },
  ] },
]
"#;

/// A spectrum whose loudest bin is below this is silence.
const AUDIBLE_DB: f32 = -60.0;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [NOTE_FLOW, SCOPE, SPECTRUM].map(str::to_owned);
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let result = file::read(LAYOUT, &enabled).and_then(|layout| {
        harness.editor.layout = layout;
        check(&mut harness, script)
    });
    crate::script_ui::enable(false);
    (harness.editor.control.take().unwrap(), result)
}

fn pane(name: &str) -> Pane {
    Pane::ExtensionInstance {
        name: name.into(),
        id: INSTANCE.into(),
    }
}

fn tile_rect(harness: &Harness, name: &str) -> Result<Rect, String> {
    let tiles = &harness.editor.layout.tree.tiles;
    tiles
        .find_pane(&pane(name))
        .and_then(|tile| tiles.rect(tile))
        .ok_or(format!("{name} has no rect in the dock"))
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    let mut verified = vec![];
    for snippet in ["try-arpeggiator", "try-arpeggiator-realtime"] {
        select_snippet(harness, snippet)?;
        verified
            .push(check_snippet(harness, script).map_err(|error| format!("{snippet}: {error}"))?);
    }
    control(harness)?
        .log
        .event("arpeggiator_visualizers_verified", json!(verified))
}

fn check_snippet(harness: &mut Harness, script: &Script) -> Result<Value, String> {
    let opened = call(harness, script, "open visualizers", &json!({}))?;
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    for name in [NOTE_FLOW, SCOPE, SPECTRUM] {
        if !harness.in_tree(&pane(name)) {
            return Err(format!("{name} is absent from the dock"));
        }
    }
    let pitches: Vec<u8> = serde_json::from_value(opened["pitches"].clone())
        .map_err(|error| format!("pitches: {error}: {opened}"))?;
    if pitches.len() < 2 {
        return Err(format!("The arpeggio has fewer than two pitches: {opened}"));
    }
    let node_id = opened["nodeId"].as_str().ok_or("Expected a node id")?;
    let input = Input {
        endpoint: Endpoint {
            track_id: opened["trackId"]
                .as_str()
                .ok_or("Expected a track id")?
                .into(),
            node_id: Some(node_id.into()),
            direction: Direction::Output,
            bus: 0,
        },
        midi_node_id: Some(node_id.into()),
    };
    let rows = note_flow_rows(harness, &pitches)?;
    let triggered = scope_notes(harness, &input, &pitches)?;
    let unpitched = Input {
        midi_node_id: None,
        ..input
    };
    let loudest = spectrum_level(harness, &unpitched)?;
    let closed = call(harness, script, "close", &json!({}))?;
    Ok(
        json!({"pitches": pitches, "note_flow_rows": rows, "scope_notes": triggered,
        "spectrum_peak": loudest, "closed": closed}),
    )
}

/// Polls the engine and draws frames until `done` returns a value or 5 s pass.
fn wait<T>(
    harness: &mut Harness,
    mut done: impl FnMut(&mut Harness) -> Result<Option<T>, String>,
    failed: impl Fn() -> String,
) -> Result<T, String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        harness.editor.refresh_timeline();
        listen(harness, 15)?;
        if let Some(value) = done(harness)? {
            return Ok(value);
        }
        if Instant::now() >= deadline {
            return Err(failed());
        }
    }
}

/// The tops of the note rows the Note Flow draws, once there is one per pitch of the clip,
/// spaced as the pitches are. Notes are filled rectangles with corner radius 2.
fn note_flow_rows(harness: &mut Harness, pitches: &[u8]) -> Result<Vec<f32>, String> {
    let area = tile_rect(harness, NOTE_FLOW)?;
    let mut seen = vec![];
    let rows = wait(
        harness,
        |harness| {
            let mut tops = vec![];
            for clipped in harness.shapes() {
                let Shape::Rect(rect) = &clipped.shape else {
                    continue;
                };
                let [r, g, b, _] = rect.fill.to_array();
                let saturated = r.max(g).max(b) - r.min(g).min(b) > 40;
                if saturated
                    && rect.corner_radius == egui::CornerRadius::same(2)
                    && area.contains(rect.rect.center())
                    && !tops
                        .iter()
                        .any(|top: &f32| (top - rect.rect.top()).abs() < 0.5)
                {
                    tops.push(rect.rect.top());
                }
            }
            tops.sort_by(f32::total_cmp);
            seen.clone_from(&tops);
            Ok(spaced_as(&tops, pitches).then_some(tops))
        },
        String::new,
    );
    rows.map_err(|_| format!("Note Flow rows {seen:?} do not match the clip's pitches {pitches:?}"))
}

/// Whether `tops` (ascending) are one row per pitch of `pitches` (ascending), the highest
/// pitch at the top, with gaps proportional to the pitch steps.
fn spaced_as(tops: &[f32], pitches: &[u8]) -> bool {
    let (Some(&high), Some(&low)) = (pitches.last(), pitches.first()) else {
        return false;
    };
    if tops.len() != pitches.len() || high == low {
        return false;
    }
    let row = (tops[tops.len() - 1] - tops[0]) / f32::from(high - low);
    tops.iter()
        .zip(pitches.iter().rev())
        .all(|(top, pitch)| (top - tops[0] - f32::from(high - pitch) * row).abs() < 1.0)
}

/// The pitches the scope triggered on, once it showed three of them, each with its curve
/// four cycles of that pitch long and audible. Any other pitch fails.
fn scope_notes(harness: &mut Harness, input: &Input, pitches: &[u8]) -> Result<Vec<u8>, String> {
    let area = tile_rect(harness, SCOPE)?;
    let mut notes = BTreeSet::new();
    let mut stray = None;
    let found = wait(
        harness,
        |harness| {
            let drawn = drawn_curve(harness, area);
            let scopes = control(harness)?.graph_scopes().ok_or("no graph scopes")?;
            let Some(display) = scopes.display(input) else {
                return Ok(None);
            };
            let audible = display.samples.iter().flatten().any(|s| s.abs() > 1e-3);
            let width = crate::scope_trigger::width(display.sample_rate, display.note);
            if display.note == crate::scope_capture::GRAPH_OUTPUT || !audible || !drawn {
                return Ok(None);
            }
            if !pitches.contains(&display.note) || display.samples.len() != width {
                stray = Some((display.note, display.samples.len(), width));
                return Err(String::new());
            }
            notes.insert(display.note);
            Ok((notes.len() >= 3.min(pitches.len())).then(|| notes.iter().copied().collect()))
        },
        String::new,
    );
    found.map_err(|_| {
        format!("The scope triggered on {notes:?}, stray (note, samples, expected) {stray:?}, not 3 of {pitches:?}")
    })
}

/// Whether a long green curve is drawn inside `area`.
fn drawn_curve(harness: &Harness, area: Rect) -> bool {
    harness.shapes().iter().any(|clipped| {
        matches!(&clipped.shape, Shape::Path(path) if
            path.stroke.color == ColorMode::Solid(Color32::LIGHT_GREEN)
                && path.points.len() > 100
                && area.contains(clipped.clip_rect.center()))
    })
}

/// The loudest bin of the spectrum and its frequency, once it is audible and drawn.
fn spectrum_level(harness: &mut Harness, input: &Input) -> Result<Value, String> {
    let area = tile_rect(harness, SPECTRUM)?;
    let mut last = None;
    let found = wait(
        harness,
        |harness| {
            let drawn = drawn_curve(harness, area);
            let scopes = control(harness)?.graph_scopes().ok_or("no graph scopes")?;
            let Some(display) = scopes.spectrum(input) else {
                return Ok(None);
            };
            let (bin, db) = display
                .bins
                .iter()
                .enumerate()
                .map(|(bin, levels)| (bin, levels[0].max(levels[1])))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or((0, crate::spectrum::FLOOR_DB));
            let hz = bin as f32 * display.sample_rate as f32 / crate::spectrum::FFT_SIZE as f32;
            last = Some((db, hz, drawn));
            Ok((drawn && db > AUDIBLE_DB).then(|| json!({"db": db, "hz": hz})))
        },
        String::new,
    );
    found.map_err(|_| format!("The spectrum is silent or not drawn: (dB, Hz, drawn) {last:?}"))
}
