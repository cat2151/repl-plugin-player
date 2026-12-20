//! `--e2e timeline-refresh`: right after a note is added, the tempo changes, an edit is
//! undone, a file with a tempo of its own is imported and taken back, a track with a clip is
//! added and removed, and a saved project is opened again,
//! what the panes draw from (the editor's projection, which the timeline, the event list and
//! Note Flow draw, and a step sequencer's grid, both kept between timeline reads) shows the
//! change and equals what a fresh read projects.
//! The test-owned cells are `tests/e2e/timeline-refresh.js`.
use super::{
    e2e_engine::{call, control},
    harness::{DEFAULT, Harness},
};
use crate::{control::Control, e2e_script::Script};
use repl_extension_api::step_sequencer::Cell;
use serde_json::{Value, json};
use std::path::Path;
use timeline_view::{Snapshot, projection::View};

const CASE: &str = "timeline-refresh";

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let mut harness = Harness::new();
    harness.editor.control = Some(app);
    let project = std::env::temp_dir().join(format!("rpp-{CASE}-{}.uapmdz", std::process::id()));
    let result = check(&mut harness, script, &project);
    let _ = std::fs::remove_file(&project);
    (harness.editor.control.take().unwrap(), result)
}

/// A grid row: its pitch and cells.
type Row = (u8, Vec<Cell>);

/// Track 0 as the panes draw it.
#[derive(Debug, PartialEq)]
struct Drawn {
    clips: Vec<(f64, f64)>,
    notes: Vec<(u8, f64, f64)>,
    events: usize,
    /// The step sequencer's first measure: its steps and the cells of each row.
    grid: Option<(usize, Vec<Row>)>,
    content: u64,
    error: Option<String>,
    /// Each other track's clips and notes.
    others: Vec<(usize, usize)>,
}

fn drawn(snapshot: &Snapshot, view: &View, instance: &str) -> Result<Drawn, String> {
    let track = view.tracks.first().ok_or("No track 0 in the timeline")?;
    let id = snapshot.light["tracks"][0]["trackId"]
        .as_str()
        .ok_or("No track 0 id")?;
    let shown = ::step_sequencer::pane_model::view::shown(instance, snapshot, id, None, None);
    Ok(Drawn {
        clips: track.clips.iter().map(|c| (c.start, c.end)).collect(),
        notes: (track.clips.iter().flat_map(|c| &c.notes))
            .map(|n| (n.pitch, n.start, n.end))
            .collect(),
        events: track.clips.iter().map(|c| c.events.len()).sum(),
        grid: shown.grid.map(|grid| {
            let rows = grid.rows.iter().map(|r| (r.pitch, r.cells.clone()));
            (grid.steps, rows.collect())
        }),
        content: shown.content,
        error: shown.error,
        others: (view.tracks.iter().skip(1))
            .map(|t| (t.clips.len(), t.clips.iter().map(|c| c.notes.len()).sum()))
            .collect(),
    })
}

/// What a frame drew after a timeline read, checked against a fresh read.
fn settled(harness: &mut Harness, script: &Script) -> Result<Drawn, String> {
    harness.editor.refresh_timeline();
    if !harness.editor.timeline_error.is_empty() {
        return Err(harness.editor.timeline_error.clone());
    }
    harness.frame(DEFAULT, vec![]);
    let snapshot = harness.editor.timeline.clone().ok_or("No timeline")?;
    // Asked of UAPMD, which the fresh read below does not do for what is kept.
    let tempos = call(harness, script, "tempos", &json!({}))?;
    let points = |tempos: &Value| -> Vec<(Option<f64>, Option<f64>)> {
        (tempos.as_array().into_iter().flatten())
            .map(|t| (t["seconds"].as_f64(), t["bpm"].as_f64()))
            .collect()
    };
    let drawn_tempos = &snapshot.heavy.tempo_map["tempos"];
    if points(drawn_tempos) != points(&tempos) {
        return Err(format!("Drawn at {drawn_tempos}, UAPMD's tempos {tempos}"));
    }
    let view = harness.editor.projected.take(&snapshot, None);
    let shown = drawn(&snapshot, &view, "drawn");
    harness.editor.projected.put(view);
    let fresh = Snapshot::from(control(harness)?.read_timeline()?);
    let afresh = drawn(&fresh, &fresh.project(), "fresh")?;
    let shown = shown?;
    if shown != afresh {
        return Err(format!("Drawn {shown:?}, read afresh {afresh:?}"));
    }
    Ok(shown)
}

fn check(harness: &mut Harness, script: &Script, project: &Path) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    control(harness)?.run(script.cell("jobs")?)?;
    let path = json!({"path": project.to_string_lossy()});
    // Each change, and whether the panes show something new after it.
    let steps = [
        ("prepare", json!({}), true),
        ("import", json!({}), true),
        ("undo", json!({}), true),
        ("add note", json!({"pitch": 64, "tick": 960}), true),
        ("tempo", json!({"bpm": 60}), true),
        ("save", path.clone(), false),
        ("add note", json!({"pitch": 67, "tick": 1440}), true),
        ("undo", json!({}), true),
        ("add track", json!({}), true),
        ("remove track", json!({}), true),
        ("load", path, true),
    ];
    let mut last: Option<Drawn> = None;
    let mut seen = vec![];
    for (title, args, changes) in steps {
        call(harness, script, title, &args)?;
        let now = settled(harness, script)?;
        if changes && last.as_ref() == Some(&now) {
            return Err(format!(
                "After {title} the panes show what they showed: {now:?}"
            ));
        }
        if now.grid.is_none() {
            return Err(format!(
                "After {title} the step sequencer has no grid: {now:?}"
            ));
        }
        seen.push(
            json!({"title": title, "notes": now.notes, "clips": now.clips,
            "events": now.events, "others": now.others}),
        );
        last = Some(now);
    }
    let loaded = &seen[seen.len() - 1]["notes"];
    let saved = seen.iter().find(|step| step["title"] == "save");
    let saved = &saved.ok_or("Not saved")?["notes"];
    if loaded != saved {
        return Err(format!("The loaded project shows {loaded}, saved {saved}"));
    }
    control(harness)?
        .log
        .event("timeline_refresh_verified", Value::from(seen))
}
