use super::{Harness, Pane, DEFAULT, NAME};
use crate::{control::Control, e2e_script::Script, graph_scopes::Input};
use eframe::egui::{epaint::ColorMode, Color32, Shape};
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
        }) || harness.text_rects(&format!("Oscilloscope · {name}")).len() != 1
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

    // The built-in is user-editable. The fixture above owns all content assertions.
    let snippet = crate::snippets::Library::default().source("builtin/try-dual-scope.js")?;
    let request = crate::execution::request(&snippet, 0, 0, crate::execution::Scope::All);
    harness.editor.execute(request)?;
    app(harness).log.event(
        "scope_delay_verified",
        json!({"processed":processed, "bypassed":bypassed, "unpitched":unpitched, "live_note":played, "clip_note":clip}),
    )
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
