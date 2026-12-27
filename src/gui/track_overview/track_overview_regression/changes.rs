//! The song changed while the Track Overview stays open: a Song of two patterns written to
//! the timeline, a placement added, moved and commented out as the Song pane asks the app, a
//! pattern edited in the step sequencer and the edit undone, a track added and a saved
//! project opened again. After each, the pane shows the change: the Song clips by their
//! pattern names, the notes in each row and a row per track.
use super::reading::{flatten, frame};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{call, listen},
    harness::{DEFAULT, Harness},
};
use eframe::egui::{self, PointerButton, Rect, Shape};
use repl_extension_api::pattern_song::Action;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// What the pane shows of one track's row.
#[derive(Debug)]
struct Row {
    /// The Song clips' names on the row, left to right, with the x they start at.
    names: Vec<(String, f32)>,
    notes: usize,
}

/// Every track's row the pane shows, top to bottom, read from the names in the name column.
fn rows(harness: &Harness) -> Vec<Row> {
    let labels: Vec<Rect> = (0..)
        .map(|track| harness.text(&format!("Track {track}")))
        .take_while(Option::is_some)
        .flatten()
        .collect();
    let mut shapes = vec![];
    for clipped in harness.shapes() {
        flatten(&clipped.shape, &mut shapes);
    }
    let spacing = match labels[..] {
        [a, b, ..] => b.top() - a.top(),
        _ => 60.0,
    };
    // The name sits 4 px below the row's top: half the gap and the name's margin.
    let row = |label: &Rect| label.top() - 4.0..label.top() - 4.0 + spacing;
    labels
        .iter()
        .map(|label| {
            let ys = row(label);
            // Right of the name column, which is 120 px from the color strip 8 px left of the name.
            let lanes = label.left() + 112.0;
            let mut names: Vec<(String, f32)> = (shapes.iter())
                .filter_map(|shape| match shape {
                    Shape::Text(text)
                        if text.galley.text().starts_with("Pattern ")
                            && ys.contains(&text.pos.y)
                            && text.pos.x > lanes =>
                    {
                        Some((text.galley.text().to_owned(), text.pos.x))
                    }
                    _ => None,
                })
                .collect();
            names.sort_by(|a, b| a.1.total_cmp(&b.1));
            // A note is opaque and in the track's color; the lane's ground is translucent and
            // an empty lane gray.
            let notes = (shapes.iter())
                .filter(|shape| match shape {
                    Shape::Rect(rect) => {
                        let (fill, at) = (rect.fill, rect.rect.center());
                        fill.a() == 255
                            && !(fill.r() == fill.g() && fill.g() == fill.b())
                            && ys.contains(&at.y)
                            && at.x > lanes
                    }
                    _ => false,
                })
                .count();
            Row { names, notes }
        })
        .collect()
}

/// Reads the timeline and draws frames until the rows the pane shows are `done`, for at most
/// four seconds.
fn until(
    harness: &mut Harness,
    what: &str,
    done: impl Fn(&[Row]) -> bool,
) -> Result<Vec<Row>, String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        listen(harness, 20)?;
        frame(harness);
        let shown = rows(harness);
        if done(&shown) {
            return Ok(shown);
        }
        if Instant::now() >= deadline {
            return Err(format!("After {what} the Track Overview shows {shown:?}"));
        }
    }
}

fn act(harness: &mut Harness, action: Action) {
    let ctx = egui::Context::default();
    harness.editor.pattern_song_action(&ctx, action);
}

fn names(rows: &[Row], track: usize) -> Vec<&str> {
    rows.get(track).map_or(vec![], |row| {
        row.names.iter().map(|(n, _)| n.as_str()).collect()
    })
}

fn xs(rows: &[Row], track: usize) -> Vec<f32> {
    rows.get(track)
        .map_or(vec![], |row| row.names.iter().map(|(_, x)| *x).collect())
}

fn notes(rows: &[Row], track: usize) -> usize {
    rows.get(track).map_or(0, |row| row.notes)
}

/// Zooms out until the whole song is in the view, so every clip's name is drawn.
fn zoom_out(harness: &mut Harness) -> Result<(), String> {
    for _ in 0..10 {
        let top = harness.text("zoom").ok_or("No zoom bar")?;
        harness.click(top.center(), PointerButton::Secondary);
    }
    Ok(())
}

pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<Value, String> {
    let project =
        std::env::temp_dir().join(format!("rpp-track-overview-{}.uapmdz", std::process::id()));
    let result = changes(harness, script, &project);
    let _ = std::fs::remove_file(&project);
    result
}

fn changes(
    harness: &mut Harness,
    script: &Script,
    project: &std::path::Path,
) -> Result<Value, String> {
    zoom_out(harness)?;
    (harness.editor.control.as_mut().ok_or("no engine")?).run(script.cell("jobs")?)?;
    call(harness, script, "song of patterns", &json!({}))?;
    listen(harness, 200)?;
    call(harness, script, "play song", &json!({}))?;
    listen(harness, 200)?;
    act(harness, Action::StopSong);
    let collection = &harness.editor.pattern_song.state.collection;
    let (first, second) = match collection.patterns[..] {
        [ref a, ref b] => (a.id, b.id),
        _ => return Err(format!("The Song has {:?}", collection.patterns)),
    };
    let lane = (collection.lanes.first()).map(|lane| lane.id);
    let lane = lane.ok_or("The Song has no lane")?;
    let (a, b) = (format!("Pattern {first}"), format!("Pattern {second}"));
    let written = until(harness, "the Song's writing", |rows| {
        names(rows, 0) == [a.as_str()]
            && names(rows, 1) == [b.as_str()]
            && xs(rows, 1) > xs(rows, 0)
            && notes(rows, 0) == 1
            && notes(rows, 1) == 1
    })?;
    // A measure's width, from the second pattern placed a measure after the first.
    let measure = xs(&written, 1)[0] - xs(&written, 0)[0];

    act(
        harness,
        Action::Place {
            pattern: first,
            lane,
            measure: 3,
        },
    );
    until(harness, "a placement at measure 3", |rows| {
        let at = xs(rows, 0);
        at.len() == 2 && ((at[1] - at[0]) - 2.0 * measure).abs() < 2.0
    })?;
    let placed = (harness
        .editor
        .pattern_song
        .state
        .collection
        .placements
        .iter())
    .find(|p| p.measure == 3)
    .map(|p| p.id)
    .ok_or("No placement at measure 3")?;
    act(
        harness,
        Action::Move {
            placement: placed,
            lane,
            measure: 5,
        },
    );
    until(harness, "the move to measure 5", |rows| {
        let at = xs(rows, 0);
        at.len() == 2 && ((at[1] - at[0]) - 4.0 * measure).abs() < 2.0
    })?;
    act(harness, Action::ToggleComment(placed));
    until(harness, "the placement commented out", |rows| {
        names(rows, 0) == [a.as_str()]
    })?;

    let edited = call(harness, script, "edit pattern", &json!({"measure": 2}))?;
    until(harness, &format!("the pattern's edit ({edited})"), |rows| {
        notes(rows, 1) == 2
    })?;
    call(harness, script, "undo", &json!({}))?;
    until(harness, "the undo", |rows| notes(rows, 1) == 1)?;

    let path = json!({"path": project.to_string_lossy()});
    call(harness, script, "save", &path)?;
    let count = |harness: &mut Harness| -> Result<usize, String> {
        let count = call(harness, script, "track count", &json!({}))?;
        (count.as_f64().map(|n| n as usize)).ok_or(format!("{count} tracks"))
    };
    let saved = count(harness)?;
    until(harness, "the save", |rows| rows.len() == saved)?;
    call(harness, script, "add track", &json!({}))?;
    until(harness, "a track added", |rows| rows.len() == saved + 1)?;
    call(harness, script, "load", &path)?;
    listen(harness, 500)?;
    let opened = count(harness)?;
    until(
        harness,
        &format!("the project of {opened} tracks opened"),
        |rows| rows.len() == opened,
    )?;
    harness.settle(DEFAULT);
    Ok(json!({"measure_px": measure, "saved_tracks": saved, "opened_tracks": opened}))
}
