//! `--e2e step-sequencer-pane`: the built-in `try-step-sequencer` runs as a picked snippet.
//! Its `builtin/step-sequencer` pane opens in the dock with the grid of track 0's first
//! measure; a click gives the pane focus, `F` places C4 on the first step and `Space`
//! plays it without editing the clip. `Shift+Space` stops and `PageDown` shows measure 2.
//! The test-owned cells are `tests/e2e/step-sequencer-pane.js`.
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::{Harness, DEFAULT},
    Pane,
};
use crate::{
    control::Control, e2e_script::Script, gui::clip_panes::step_sequencer_focus, snippets::Library,
};
use eframe::egui::{PointerButton, Rect, Shape};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const NAME: &str = crate::extension::STEP_SEQUENCER;
const SNIPPET: &str = "try-step-sequencer";
const INSTANCE: &str = "steps";
const CASE: &str = "step-sequencer-pane";
/// C4 on the first sixteenth of the clip at the timeline's start: pitch, start and end beat.
const PLACED: (u8, f64, f64) = (60, 0.0, 0.25);

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [NAME.to_owned()];
    let mut harness = Harness::with_extensions(&enabled);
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

fn pick_snippet(harness: &mut Harness) -> Result<(), String> {
    let snippet = Library::default()
        .load()?
        .into_iter()
        .find(|snippet| snippet.group == "Built-in" && snippet.name == SNIPPET)
        .ok_or(format!("no built-in {SNIPPET}"))?;
    let request = crate::snippet_insert::insert(&mut String::new(), 0, &snippet);
    control(harness)?.run_request_result(&request)?;
    harness.settle(DEFAULT);
    Ok(())
}

/// The user's way after start: the `snippets` key, a filter, `Enter`, and the frames the
/// run's overlay takes.
fn pick_with_keys(harness: &mut Harness) -> Result<(), String> {
    harness.editor.startup.update(true, false);
    harness.settle(DEFAULT);
    press(
        harness,
        crate::keybinds::text(crate::keybinds::Command::Snippets),
    );
    harness.settle(DEFAULT);
    harness.frame(
        DEFAULT,
        vec![eframe::egui::Event::Text("step sequencer".into())],
    );
    harness.settle(DEFAULT);
    press(harness, "Enter");
    let deadline = Instant::now() + Duration::from_secs(20);
    while harness.editor.snippet_execution.is_pending()
        || harness.editor.script_editor.snippets_open()
    {
        if Instant::now() >= deadline {
            return Err("The picked snippet did not run".into());
        }
        harness.frame(DEFAULT, vec![]);
    }
    harness.settle(DEFAULT);
    Ok(())
}

/// Frames until `done` accepts the pane's state, which the timeline is read again for.
fn wait_state(
    harness: &mut Harness,
    script: &Script,
    what: &str,
    done: impl Fn(&Harness, &Value) -> bool,
) -> Result<Value, String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.editor.refresh_timeline();
        listen(harness, 20)?;
        let state = cell(harness, script, "state")?;
        if done(harness, &state) {
            return Ok(state);
        }
        if Instant::now() >= deadline {
            let drawn = ["C4", "◀", "▶", "1", "2"].map(|text| (text, visible(harness, text)));
            return Err(format!("{what}: {state}; drawn {drawn:?}"));
        }
    }
}

/// Track 0's notes in the timeline projection (what Note Flow and the timeline draw).
fn shown(harness: &mut Harness) -> Result<Vec<(u8, f64, f64)>, String> {
    let view = timeline_view::projection::project(&control(harness)?.read_timeline()?);
    let track = view.tracks.first().ok_or("No track 0 in the timeline")?;
    Ok((track.clips.iter())
        .flat_map(|clip| &clip.notes)
        .map(|n| (n.pitch, n.start, n.end))
        .collect())
}

/// Presses and releases `text`; `Space` also types its text, as a real keyboard does.
fn press(harness: &mut Harness, text: &str) {
    let event = |pressed| crate::keybinds::key_event(text, pressed).expect("a key of A10");
    let mut down = vec![event(true)];
    if text.ends_with("Space") {
        down.push(eframe::egui::Event::Text(" ".into()));
    }
    harness.frame(DEFAULT, down);
    harness.frame(DEFAULT, vec![event(false)]);
}

/// Where `needle` is drawn inside its clip rect (a grid row scrolled away is not).
fn visible(harness: &Harness, needle: &str) -> Vec<Rect> {
    fn find(shape: &Shape, clip: Rect, needle: &str, found: &mut Vec<Rect>) {
        match shape {
            Shape::Text(text) if text.galley.text() == needle => {
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                if clip.contains(rect.center()) {
                    found.push(rect);
                }
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, clip, needle, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    for shape in harness.shapes() {
        find(&shape.shape, shape.clip_rect, needle, &mut found);
    }
    found
}

/// The measure number drawn between a `◀` and a `▶` of the same row. A label in a wrapped
/// row is laid out from the row's start, so its right edge is where its text ends.
fn measure_label(harness: &Harness, measure: u64) -> bool {
    let numbers = visible(harness, &measure.to_string());
    let same_row = |a: &Rect, b: &Rect| (a.center().y - b.center().y).abs() < a.height() / 2.0;
    visible(harness, "◀").iter().any(|previous| {
        visible(harness, "▶").iter().any(|next| {
            same_row(previous, next)
                && numbers.iter().any(|number| {
                    same_row(previous, number)
                        && (previous.right()..=next.left()).contains(&number.right())
                })
        })
    })
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    let track = cell(harness, script, "track 0")?;
    pick_with_keys(harness)?;
    let pane = Pane::ExtensionInstance {
        name: NAME.into(),
        id: INSTANCE.into(),
    };
    if !harness.in_tree(&pane) {
        return Err("The snippet opened no step sequencer in the dock".into());
    }
    // The grid of the first measure: a label for each row and a row of cells for each.
    let opened = wait_state(harness, script, "No grid of measure 1", |harness, s| {
        s["measure"].as_f64() == Some(1.0)
            && s["trackId"] == track
            && s["rows"].as_f64().is_some_and(|rows| rows > 0.0)
            && s["cellRows"].as_f64() == s["rows"].as_f64()
            && s["error"] == "none"
            && !visible(harness, "C4").is_empty()
            && measure_label(harness, 1)
    })?;
    let cursor = ["pitch", "step"].map(|key| opened["cursor"][key].as_f64());
    if cursor != [Some(60.0), Some(0.0)] {
        return Err(format!("The cursor starts at {}", opened["cursor"]));
    }
    let first = first_stop(harness, script)?;
    cell(harness, script, "trace the plugin input")?;
    let at = (harness.text("meas. 1"))
        .ok_or("The toolbar is not drawn")?
        .center();
    harness.click(at, PointerButton::Primary);
    let focus = step_sequencer_focus(&(NAME.to_owned(), Some(INSTANCE.to_owned())));
    if !harness.ctx.memory(|memory| memory.has_focus(focus)) {
        return Err("A click did not give the pane focus".into());
    }
    press(harness, "F");
    let notes = shown(harness)?;
    let placed = matches!(notes[..], [(pitch, start, end)]
        if pitch == PLACED.0 && (start - PLACED.1).abs() < 1e-3 && (end - PLACED.2).abs() < 1e-3);
    if !placed {
        return Err(format!("After F the timeline shows {notes:?}"));
    }
    press(harness, "Space");
    listen(harness, 100)?;
    if cell(harness, script, "transport")?["playing"] != true {
        return Err("Space did not start playback".into());
    }
    if shown(harness)? != notes {
        return Err("Space edited the clip".into());
    }
    // The audition is the first note-on; the loop plays the note again.
    let deadline = Instant::now() + Duration::from_secs(12);
    let heard = loop {
        listen(harness, 100)?;
        let ons = cell(harness, script, "C4 note-ons")?;
        if ons.as_f64().is_some_and(|ons| ons >= 2.0) {
            break ons;
        }
        if Instant::now() >= deadline {
            return Err(format!("C4 reached the plugin {ons} times"));
        }
    };
    let stops = stops(harness, script, focus)?;
    press(harness, "PageDown");
    let paged = wait_state(harness, script, "PageDown", |harness, s| {
        s["measure"].as_f64() == Some(2.0) && s["error"] == "none" && measure_label(harness, 2)
    })?;
    let kept = restore(harness, script)?;
    control(harness)?.log.event(
        "step_sequencer_pane_verified",
        json!({"opened": opened, "notes": notes, "c4_note_ons": heard, "paged": paged,
            "kept": kept, "first": first, "stops": stops}),
    )
}

/// The first stop after start: the snippet's own playback, with nothing stopped since, and a
/// click on the toolbar giving the pane focus; `Shift+Space` stops it.
fn first_stop(harness: &mut Harness, script: &Script) -> Result<Value, String> {
    let before = cell(harness, script, "transport")?;
    let at = (harness.text("meas. 1"))
        .ok_or("The toolbar is not drawn")?
        .center();
    harness.click(at, PointerButton::Primary);
    let focus = step_sequencer_focus(&(NAME.to_owned(), Some(INSTANCE.to_owned())));
    let focused = harness.ctx.memory(|memory| memory.has_focus(focus));
    press(harness, "Shift+Space");
    listen(harness, 200)?;
    let soon = cell(harness, script, "transport")?;
    listen(harness, 1500)?;
    let later = cell(harness, script, "transport")?;
    let case = json!({"before": before["playing"], "focused": focused, "soon": soon["playing"],
        "later": later["playing"], "state": later["state"]});
    control(harness)?
        .log
        .event("step_sequencer_first_stop", case.clone())?;
    if before["playing"] != true
        || !focused
        || soon["playing"] != false
        || later["playing"] != false
    {
        return Err(format!(
            "Shift+Space did not stop the first playback: {case}"
        ));
    }
    Ok(case)
}

/// `Shift+Space` in the focused pane stops the transport: right away, after `R` turned the
/// pane's loop on, right after `Space` restarted playback, and after `Ctrl+P` and `S`. The
/// transport plays again before each.
fn stops(harness: &mut Harness, script: &Script, focus: eframe::egui::Id) -> Result<Value, String> {
    let mut seen = vec![picked_and_stopped(harness, script, focus)?];
    cell(harness, script, "startup keys")?;
    let executions = control(harness)?.log.execution;
    // `Ctrl+P` (play-loop.js) restarts the playback, and `S` is sent without a loop.
    for keys in [&[][..], &["R"], &["Space"], &["Ctrl+P", "S"]] {
        cell(harness, script, "play again")?;
        listen(harness, 300)?;
        for key in keys {
            press(harness, key);
            listen(harness, 100)?;
        }
        press(harness, "Shift+Space");
        let focused = harness.ctx.memory(|memory| memory.has_focus(focus));
        listen(harness, 200)?;
        let soon = cell(harness, script, "transport")?;
        listen(harness, 1500)?;
        let later = cell(harness, script, "transport")?;
        let case = json!({"keys": keys, "focused": focused, "soon": soon["playing"],
            "later": later["playing"]});
        if !focused || soon["playing"] != false || later["playing"] != false {
            return Err(format!("Shift+Space did not stop the transport: {case}"));
        }
        seen.push(case);
    }
    if control(harness)?.log.execution != executions + 1 {
        return Err("Ctrl+P did not run play-loop.js".into());
    }
    Ok(json!(seen))
}

/// The user's way: the snippet picked again plays, a click on a cell of the grid (right of
/// the `C4` label) gives the pane focus, and `Shift+Space` stops the snippet's playback.
fn picked_and_stopped(
    harness: &mut Harness,
    script: &Script,
    focus: eframe::egui::Id,
) -> Result<Value, String> {
    pick_snippet(harness)?;
    listen(harness, 500)?;
    let before = cell(harness, script, "transport")?;
    let label = *visible(harness, "C4").first().ok_or("No C4 row label")?;
    let at = label.right_center() + eframe::egui::vec2(3.0 * label.height(), 0.0);
    harness.click(at, PointerButton::Primary);
    let focused = harness.ctx.memory(|memory| memory.has_focus(focus));
    press(harness, "Shift+Space");
    listen(harness, 200)?;
    let soon = cell(harness, script, "transport")?;
    listen(harness, 1500)?;
    let later = cell(harness, script, "transport")?;
    let case = json!({"keys": ["pick", "click grid"], "before": before["playing"],
        "focused": focused, "soon": soon["playing"], "later": later["playing"]});
    if before["playing"] != true
        || !focused
        || soon["playing"] != false
        || later["playing"] != false
    {
        return Err(format!(
            "Shift+Space did not stop the picked snippet: {case}"
        ));
    }
    Ok(case)
}

/// The saved inputs carry the paged measure with the track; loading a saved measure, as a
/// restart does, shows it.
fn restore(harness: &mut Harness, script: &Script) -> Result<Value, String> {
    use crate::gui::pane_inputs::Inputs;
    use ::step_sequencer::pane_model::view::Kept;
    let key = (NAME.to_owned(), Some(INSTANCE.to_owned()));
    let layout = harness.editor.layout.clone();
    let mut place = (harness.editor.input_places(&layout).remove(&key))
        .ok_or("The saved inputs have no step sequencer")?;
    let kept = place
        .step
        .clone()
        .ok_or("The saved place keeps no measure")?;
    if kept.measure != 2 {
        return Err(format!("The saved place keeps {kept:?}"));
    }
    place.step = Kept::new(3, "chromatic".into(), kept.zoom);
    harness
        .editor
        .load_input_places(Inputs::from([(key, place)]));
    wait_state(harness, script, "A loaded measure", |harness, s| {
        s["measure"].as_f64() == Some(3.0)
            && s["rowSet"] == "chromatic"
            && s["error"] == "none"
            && measure_label(harness, 3)
    })?;
    Ok(json!({"saved": kept.measure, "rows": kept.rows, "zoom": kept.zoom}))
}
