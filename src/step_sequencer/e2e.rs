//! `step-sequencer`: `repl.stepSequencer` edits track 0's clip during a loop. The cells are
//! `tests/e2e/step-sequencer.js` and check the clip and the plugin input; this checks what
//! the timeline projection (what Note Flow and the timeline draw) shows after each edit.
use crate::{control::Control, e2e_script::Script, execution};
use serde_json::{json, Value};

/// Pitch, start and end beat of each note.
type Notes = &'static [(u8, f64, f64)];

const C4: (u8, f64, f64) = (60, 4.0, 5.0);
const EDITS: [(&str, Notes); 6] = [
    ("toggle places C4", &[(60, 4.0, 4.25)]),
    ("extend", &[(60, 4.0, 4.5)]),
    ("shorten", &[(60, 4.0, 4.25)]),
    ("resize C4 to step 4", &[C4]),
    ("draw from D4 to E4", &[C4, (62, 5.0, 5.5), (64, 5.5, 5.75)]),
    ("undo the drawing", &[C4]),
];

fn cell(app: &mut Control, title: &str, code: String) -> Result<Value, String> {
    let request = execution::request(&code, 0, 0, execution::Scope::All);
    let value = app
        .run_request_result(&request)
        .map_err(|e| format!("E2E cell '{title}' failed: {e}"))?;
    let value = serde_json::from_str(&value).unwrap_or(Value::String(value));
    app.log.event(
        "e2e_cell",
        json!({"case":"step-sequencer","title":title,"value":value}),
    )?;
    Ok(value)
}

fn run_cell(app: &mut Control, script: &Script, title: &str) -> Result<Value, String> {
    cell(app, title, script.cell(title)?.to_owned())
}

/// Track 0's notes in the projection, by start.
fn shown(app: &Control) -> Result<Vec<(u8, f64, f64)>, String> {
    let view = crate::timeline::projection::project(&app.read_timeline()?);
    let track = view.tracks.first().ok_or("No track 0 in the timeline")?;
    let mut notes: Vec<_> = (track.clips.iter())
        .flat_map(|clip| &clip.notes)
        .map(|n| (n.pitch, n.start, n.end))
        .collect();
    notes.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    Ok(notes)
}

fn expect(app: &mut Control, title: &str, expected: Notes) -> Result<(), String> {
    let notes = shown(app)?;
    app.log
        .event("step_sequencer_view", json!({"after":title,"notes":notes}))?;
    let same = notes.len() == expected.len()
        && notes
            .iter()
            .zip(expected)
            .all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-3 && (a.2 - b.2).abs() < 1e-3);
    if !same {
        return Err(format!(
            "After '{title}' the timeline shows {notes:?}, expected {expected:?}"
        ));
    }
    Ok(())
}

pub fn run(app: &mut Control, script: &Script) -> Result<(), String> {
    app.run(&script.lib)?;
    run_cell(app, script, "a looping clip on track 0")?;
    run_cell(app, script, "select measure 2")?;
    for (index, (title, expected)) in EDITS.into_iter().enumerate() {
        // Each edit cell returns the pane's error, or "ok".
        let error = run_cell(app, script, title)?;
        if error != "ok" {
            return Err(format!("'{title}': {error}"));
        }
        expect(app, title, expected)?;
        if index == 0 {
            run_cell(app, script, "the placed note reaches the plugin")?;
        }
    }
    for title in [
        "loop and solo measures 2 to 3",
        "page outside the clip fails and stays",
        "notes cut while sounding go silent",
        "notes cut just before their head stay silent",
        "adjacent notes of one pitch",
        "removing the last note keeps the clip length",
    ] {
        run_cell(app, script, title)?;
    }
    let title = "steps sound on the timeline beats";
    // A 60 BPM clip without a master tempo map, then a 120 BPM clip under a 100 BPM map.
    for args in [
        json!({"bpm":60, "tempo":null}),
        json!({"bpm":120, "tempo":100}),
    ] {
        cell(app, title, script.call(title, &args)?)?;
    }
    let measured = run_cell(app, script, "measured measure lengths")?;
    if measured.as_array().map(Vec::len) != Some(2) {
        return Err(format!("The tempo cells did not both finish: {measured}"));
    }
    app.log.event("step_sequencer_verified", json!({}))
}
