//! A `builtin/event-list` pane opened by a script on a track imported from an SMF whose
//! meter changes; the rows of Notes mode are read from the drawn text, then the cursor is
//! moved by a click and keys in Raw mode. Then a loop plays a longer track in the same pane, whose playing row is followed.
//! Then `Ctrl+→`/`Ctrl+←` switch the pane's track, and clicks and moves sound the
//! notes of a row.
//! Then the imported track plays and loops from its rows, and last its rows are edited, by
//! keys and by values typed into their cells, and rows are inserted and rewritten.
mod audition;
mod cells;
mod edit;
mod insert;
pub(in crate::gui) mod keys;
mod playback;
pub(in crate::gui) mod playing;
mod tracks;

use crate::gui::dock::{
    file,
    harness::{Harness, DEFAULT},
    Pane,
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{epaint::Shape, Rect};
use std::time::{Duration, Instant};

const NAME: &str = crate::extension::EVENT_LIST;
const INSTANCE: &str = "events";

const LAYOUT: &str = r#"
[root]
row = [
  { width = 1, tabs = [
    { view = "editor", active = true },
    { view = "main" },
  ] },
  { width = 2, view = "builtin/event-list", instance = "events" },
]
"#;

/// The note-ons of `tests/e2e/event-list.js` top to bottom: note, MBT (without the spaces
/// that right-align its parts).
const NOTES: [(&str, &str); 6] = [
    ("C4", "1:1:0"),
    ("D4", "1:2:0"),
    ("E4", "1:3:0"),
    ("F4", "1:4:0"),
    ("G4", "3:1:0"),
    ("A4", "3:2:0"),
];
/// The empty measure 2 has a row of its own in Notes mode, between F4 and G4.
const EMPTY_MEASURE: &str = "2";
/// Program change 5 and CC7 = 100 as MIDI 2.0 UMPs above the first note, folded into one row
/// in Notes mode.
const CONTROLS: &str = "Program, Volume ×2";
/// Two controls and a note-on and note-off for each note.
const ROWS: usize = 2 + NOTES.len() * 2;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [NAME.to_owned()];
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

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let control = harness.editor.control.as_mut().unwrap();
    control.run(&script.lib)?;
    control.run(script.cell("prepare track")?)?;
    let listed = control.eval(script.cell("listed track")?, "E2E: event list track")?;
    let listed: String = serde_json::from_str(&listed).map_err(|e| format!("{listed}: {e}"))?;
    harness.editor.refresh_timeline();
    if !harness.editor.timeline_error.is_empty() {
        return Err(harness.editor.timeline_error.clone());
    }
    let control = harness.editor.control.as_mut().unwrap();
    control.run(script.cell("open pane")?)?;
    harness.settle(DEFAULT);
    let pane = Pane::ExtensionInstance {
        name: NAME.into(),
        id: INSTANCE.into(),
    };
    if !harness.in_tree(&pane) {
        return Err("The event list is absent from the dock".into());
    }
    let key = (NAME.to_owned(), Some(INSTANCE.to_owned()));
    let followed = harness.editor.clip_panes.track(&key).map(str::to_owned);
    if followed.as_deref() != Some(listed.as_str()) {
        return Err(format!("The pane follows {followed:?}, not {listed}"));
    }
    wait_for_rows(harness)?;
    let rows = check_rows(harness)?;
    let steps = keys::check(harness, ROWS)?;
    let followed = playing::check(harness, script, ROWS)?;
    let switched = tracks::check(harness, &followed.long, &listed)?;
    let auditioned = audition::check(harness, script)?;
    let transport_steps = playback::check(harness, script, &listed)?;
    let edits = edit::check(harness, script, &listed)?;
    let typed = cells::check(harness, script)?;
    let inserted = insert::check(harness, script)?;
    harness.editor.control.as_mut().unwrap().log.event(
        "event_list_verified",
        serde_json::json!({
            "track": listed,
            "note_rows": rows,
            "cursor_steps": steps,
            "shown_before_playing": followed.shown,
            "followed_playing_row": followed.marked,
            "track_switches": switched,
            "auditions": auditioned,
            "transport_steps": transport_steps,
            "edits": edits,
            "typed_cells": typed,
            "inserted_rows": inserted.rows,
            "clip_durations_around_ctrl_d": inserted.durations,
        }),
    )
}

/// Draws frames while the timeline is read again until every note is listed.
fn wait_for_rows(harness: &mut Harness) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        let missing: Vec<_> = NOTES
            .iter()
            .filter(|(note, _)| harness.text_rects(note).is_empty())
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("Notes not listed: {missing:?}"));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The drawn texts equal to `wanted` once the spaces are left out that right-align the parts
/// of MBT and the numbers of the `Event` column, top to bottom.
pub(in crate::gui) fn text_rects(harness: &Harness, wanted: &str) -> Vec<Rect> {
    fn find(shape: &Shape, wanted: &str, found: &mut Vec<Rect>) {
        match shape {
            Shape::Text(text) if text.galley.text().replace(' ', "") == wanted => {
                found.push(Rect::from_min_size(text.pos, text.galley.size()));
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| find(shape, wanted, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    for shape in harness.shapes() {
        find(&shape.shape, wanted, &mut found);
    }
    found.sort_by(|a, b| a.top().total_cmp(&b.top()));
    found
}

/// The top of each note's row in Notes mode, after checking the row's cells, the order of
/// rows, the row of the empty measure and that no note-off has a row.
fn check_rows(harness: &Harness) -> Result<Vec<f32>, String> {
    let one = |text: &str| -> Result<Rect, String> {
        match harness.text_rects(text)[..] {
            [rect] => Ok(rect),
            ref found => Err(format!("{text:?} is drawn {} times", found.len())),
        }
    };
    let in_row = |text: &str, row: Rect| {
        let found = text_rects(harness, text);
        found
            .iter()
            .any(|rect| (rect.center().y - row.center().y).abs() < row.height() / 2.0)
    };
    for header in ["Event", "Delta", "Tick", "Raw"] {
        if !harness.text_rects(header).is_empty() {
            return Err(format!("Notes mode shows the {header:?} column"));
        }
    }
    let mut tops = Vec::new();
    let mut every = Vec::new();
    let row = one(CONTROLS)?;
    if !in_row("1:1:0", row) {
        return Err(format!("{CONTROLS} is not a row at 1:1:0"));
    }
    let mut above = row.top();
    every.push(row.top());
    for (index, (note, mbt)) in NOTES.into_iter().enumerate() {
        let row = one(note)?;
        if row.top() <= above {
            return Err(format!("{note} is not below the previous row"));
        }
        // Every note has velocity 100, so only the first shows it.
        let velocity = (index == 0).then_some("100");
        for cell in [Some(mbt), Some("240"), velocity].into_iter().flatten() {
            if !in_row(cell, row) {
                return Err(format!("The {note} row has no {cell:?}"));
            }
        }
        if note == "G4" {
            let empty = text_rects(harness, EMPTY_MEASURE);
            let between = |rect: &Rect| rect.top() > above && rect.top() < row.top();
            let measure = empty.into_iter().find(between);
            every.push(measure.ok_or("Measure 2 has no row above G4")?.top());
        }
        above = row.top();
        tops.push(row.top());
        every.push(row.top());
    }
    // Rows one after another: no note-off row between them.
    let steps: Vec<f32> = every.windows(2).map(|pair| pair[1] - pair[0]).collect();
    if steps.iter().any(|step| (step - steps[0]).abs() > 0.5) {
        return Err(format!(
            "Rows are apart by {steps:?}, as if note-offs had rows"
        ));
    }
    Ok(tops)
}
