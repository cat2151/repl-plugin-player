use super::{Harness, Pane, DEFAULT, NAME};
use crate::{control::Control, e2e_script::Script, graph_scopes::Input};
use eframe::egui::{self, epaint::ColorMode, Color32, PointerButton, Shape};
use repl_extension_api::audio::{Direction, Endpoint};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let mut harness = Harness::with_extensions(&[NAME.into()]);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let result = check(&mut harness, script);
    crate::script_ui::enable(false);
    (harness.editor.control.take().unwrap(), result)
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let code = script.cell("prepare comparison")?;
    let mut result = String::new();
    for _ in 0..2 {
        result = app(harness).eval(code, "E2E: open and bind delay scopes")?;
        harness.editor.refresh_timeline();
        harness.settle(DEFAULT);
    }
    let addresses: Value = serde_json::from_str(&result).map_err(|error| error.to_string())?;
    let effect_input = Endpoint {
        track_id: addresses["trackId"]
            .as_str()
            .ok_or("Expected a track id")?
            .into(),
        node_id: Some(
            addresses["nodeId"]
                .as_str()
                .ok_or("Expected a node id")?
                .into(),
        ),
        direction: Direction::Input,
        bus: 0,
    };
    let effect_output = Endpoint {
        direction: Direction::Output,
        ..effect_input.clone()
    };
    let input = Input {
        endpoint: effect_input,
        midi_node_id: None,
    };
    let output = Input {
        endpoint: effect_output,
        midi_node_id: None,
    };
    for (name, direction) in [("before", "Input"), ("after", "Output")] {
        if !harness.in_tree(&Pane::ExtensionInstance {
            name: NAME.into(),
            id: name.into(),
        }) || harness
            .text(&format!(
                "Oscilloscope · Track 0 · Surge XT Effects · {direction} 0"
            ))
            .is_none()
            || harness
                .text(&format!("Track 0 · Surge XT Effects · {direction} 0"))
                .is_none()
        {
            return Err(format!(
                "The Delay {direction} bus is not selected in the {name} scope"
            ));
        }
    }
    if harness.in_tree(&Pane::Extension(NAME.into())) {
        return Err("The original blank scope took up a third pane".into());
    }
    app(harness).run(script.cell("start note")?)?;
    let processed = wait_for_signals(harness, &input, &output, None, None)?;
    let pair = crate::graph_scopes::Pair([input.endpoint.clone(), output.endpoint.clone()]);
    compare_spectrum(harness, pair)?;
    app(harness).run(&script.call("bypass", &json!({"instance": addresses["instance"]}))?)?;
    let bypassed = wait_for_signals(harness, &input, &output, Some(processed), None)?;

    let node_id = app(harness).eval(
        script.cell("select pitched plugin outputs")?,
        "E2E: select instrument output and MIDI source",
    )?;
    let node_id: String = serde_json::from_str(&node_id).map_err(|error| error.to_string())?;
    let dry = Input {
        endpoint: Endpoint {
            node_id: Some(node_id.clone()),
            ..output.endpoint.clone()
        },
        midi_node_id: Some(node_id.clone()),
    };
    let wet = Input {
        midi_node_id: Some(node_id),
        ..output
    };
    harness.settle(DEFAULT);
    if harness.text("Track 0 · Surge XT · Output 0").is_none() {
        return Err("The instrument output is not selected in the first scope".into());
    }
    let unpitched = wait_for_signals(harness, &dry, &wet, Some(bypassed), None)?;
    app(harness).run(&script.call("change pitch", &json!({"previous": 60, "next": 69}))?)?;
    let played = wait_for_signals(harness, &dry, &wet, Some(unpitched), Some(69))?;
    app(harness).run(&script.call("play MIDI clip", &json!({"previous": 69, "pitch": 55}))?)?;
    let clip = wait_for_signals(harness, &dry, &wet, Some(played), Some(55))?;
    let listed = chosen_in_list(harness, script, &dry, 55)?;
    let replaced = follows_replaced_instrument(harness, script, &dry, 62)?;

    let master = app(harness).eval(
        script.cell("prepare master comparison")?,
        "E2E: add Master effect for spectrum comparison",
    )?;
    let node_id: String = serde_json::from_str(&master).map_err(|error| error.to_string())?;
    let master = [Direction::Input, Direction::Output].map(|direction| Endpoint {
        track_id: String::new(),
        node_id: Some(node_id.clone()),
        direction,
        bus: 0,
    });
    compare_spectrum(harness, crate::graph_scopes::Pair(master))?;

    // The built-in is user-editable. The fixture above owns all content assertions.
    let snippet = crate::snippets::Library::default().source("builtin/try-dual-scope.js")?;
    let request = crate::execution::request(&snippet, 0, 0, crate::execution::Scope::All);
    harness.editor.execute(request)?;
    app(harness).log.event(
        "scope_delay_verified",
        json!({"processed":processed, "bypassed":bypassed, "unpitched":unpitched, "live_note":played, "clip_note":clip, "listed":listed, "replaced":replaced}),
    )
}

fn compare_spectrum(harness: &mut Harness, pair: crate::graph_scopes::Pair) -> Result<(), String> {
    let (control, result) =
        super::check_effect_spectrum(harness.editor.control.take().unwrap(), pair);
    harness.editor.control = Some(control);
    crate::script_ui::set_enabled_extensions(&harness.editor.layout.extensions);
    result
}

/// Panes whose input is chosen in their list, the instrument's output and the track's
/// output, read the notes of the plugin that receives the track's MIDI.
fn chosen_in_list(
    harness: &mut Harness,
    script: &Script,
    instrument: &Input,
    note: u8,
) -> Result<[u8; 2], String> {
    app(harness).run(script.cell("open listed scopes")?)?;
    harness.settle(DEFAULT);
    let track = Input {
        endpoint: Endpoint {
            node_id: None,
            ..instrument.endpoint.clone()
        },
        ..instrument.clone()
    };
    let mut notes = [0; 2];
    for (index, (label, input)) in [
        ("Track 0 · Surge XT · Output 0", instrument),
        ("Track 0", &track),
    ]
    .into_iter()
    .enumerate()
    {
        let shown = harness.text_rects(label);
        // Panes are narrow; a label's center can lie over the next pane.
        let combo = harness
            .text("Select input")
            .ok_or("No listed scope is left to choose")?;
        harness.click(
            combo.left_center() + egui::vec2(4.0, 0.0),
            PointerButton::Primary,
        );
        let item = harness
            .text_rects(label)
            .into_iter()
            .find(|rect| !shown.contains(rect))
            .ok_or_else(|| format!("{label:?} is not in the scope's list"))?;
        harness.click(
            item.left_center() + egui::vec2(4.0, 0.0),
            PointerButton::Primary,
        );
        notes[index] = wait_for_note(harness, label, input, note)?;
    }
    Ok(notes)
}

/// The pane that chose the track's output in its list keeps reading the notes of the
/// plugin that receives the track's MIDI after the instrument is replaced.
fn follows_replaced_instrument(
    harness: &mut Harness,
    script: &Script,
    instrument: &Input,
    note: u8,
) -> Result<Value, String> {
    let result = app(harness).eval(
        &script.call("replace instrument", &json!({"pitch": note}))?,
        "E2E: replace the track's instrument",
    )?;
    let replaced: Value = serde_json::from_str(&result).map_err(|error| error.to_string())?;
    // The harness's frames skip the GUI's periodic snapshot read.
    harness.editor.refresh_timeline();
    let track = Input {
        endpoint: Endpoint {
            node_id: None,
            ..instrument.endpoint.clone()
        },
        midi_node_id: Some(
            replaced["nodeId"]
                .as_str()
                .ok_or("Expected the new instrument's node id")?
                .into(),
        ),
    };
    if let Err(error) = wait_for_note(harness, "Track 0", &track, note) {
        let stale = Input {
            midi_node_id: instrument.midi_node_id.clone(),
            ..track
        };
        let display = app(harness).graph_scopes().unwrap().display(&stale);
        let seen = display.map(|display| (display.note, display.samples.len()));
        return Err(format!(
            "{error}; with the replaced instrument's MIDI source: {seen:?}"
        ));
    }
    Ok(replaced)
}

fn wait_for_note(
    harness: &mut Harness,
    label: &str,
    input: &Input,
    note: u8,
) -> Result<u8, String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        harness.frame(DEFAULT, vec![]);
        let display = app(harness).graph_scopes().unwrap().display(input);
        if display.as_ref().is_some_and(|display| {
            display.note == note
                && display.samples.len() == crate::scope_trigger::width(display.sample_rate, note)
        }) {
            return Ok(note);
        }
        if Instant::now() >= deadline {
            let seen = display.map(|display| (display.note, display.samples.len()));
            return Err(format!(
                "{label:?} chosen in the list does not follow note {note}: {seen:?}"
            ));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn app(harness: &mut Harness) -> &mut Control {
    harness.editor.control.as_mut().unwrap()
}

fn wait_for_signals(
    harness: &mut Harness,
    input: &Input,
    output: &Input,
    after_bypass: Option<u64>,
    note: Option<u8>,
) -> Result<u64, String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        harness.frame(DEFAULT, vec![]);
        let drawn = harness.shapes().iter().filter(|entry| {
            matches!(&entry.shape, Shape::Path(path) if
                path.stroke.color == ColorMode::Solid(Color32::LIGHT_GREEN) && path.points.len() > 100)
        }).count();
        if let Some((before, after)) = app(harness)
            .graph_scopes()
            .unwrap()
            .display_pair(input, output)
        {
            let audible =
                |samples: &[[f32; 2]]| samples.iter().flatten().any(|sample| sample.abs() > 1e-3);
            let matches_signal = after_bypass.map_or(before.samples != after.samples, |previous| {
                before.first_sample > previous && before.samples == after.samples
            });
            let (expected_note, width) = note.map_or(
                (
                    crate::scope_capture::GRAPH_OUTPUT,
                    before.sample_rate as usize / 50,
                ),
                |note| (note, crate::scope_trigger::width(before.sample_rate, note)),
            );
            let matches_pitch = before.note == expected_note
                && after.note == expected_note
                && before.samples.len() == width
                && after.samples.len() == width;
            if drawn == 2
                && audible(&before.samples)
                && audible(&after.samples)
                && matches_signal
                && matches_pitch
            {
                return Ok(before.first_sample);
            }
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "No pair of populated, aligned scope curves (equal: {}, drawn: {drawn}, note: {note:?})",
                after_bypass.is_some(),
            ));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(10));
    }
}
