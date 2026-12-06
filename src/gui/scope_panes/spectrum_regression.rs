//! Two `builtin/spectrum` panes, each showing the spectrum of the input its selector chose.
use crate::gui::dock::{
    file,
    harness::{Harness, DEFAULT},
    Pane,
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{self, Color32, Event, PointerButton, Shape};
use repl_extension_api::audio::{Direction, Endpoint};
use repl_extension_api::signal_graph::AudioObservation;
use std::time::{Duration, Instant};

const NAME: &str = "builtin/spectrum";

const LAYOUT: &str = r#"
[root]
column = [
  { height = 1, tabs = [
    { view = "main", active = true },
    { column = [
      { height = 4, view = "builtin/spectrum", instance = "left" },
      { height = 1, view = "log" },
    ] },
  ] },
  { height = 2, tabs = [
    { view = "editor", active = true },
    { view = "console" },
  ] },
  { height = 2, view = "builtin/signal-graph" },
]
"#;

/// Where 110 Hz (note 45) and 880 Hz (note 81) lie on the axis: logarithmic from 20 Hz
/// to 1 kHz over the left half.
const LOW: f32 = 0.217_9;
const HIGH: f32 = 0.483_7;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [NAME.to_owned(), crate::extension::SIGNAL_GRAPH.to_owned()];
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
    for cell in ["open second pane", "prepare tracks"] {
        harness
            .editor
            .control
            .as_mut()
            .unwrap()
            .run(script.cell(cell)?)?;
    }
    let right = Pane::ExtensionInstance {
        name: NAME.into(),
        id: "right".into(),
    };
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    if !harness.in_tree(&right) {
        return Err("The second spectrum is absent from the dock".into());
    }
    choose(harness, false, "Select input", "Track 0")?;
    choose(harness, true, "Select input", "Track 1")?;
    check_observers(harness, &[0, 1])?;
    harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .run(script.cell("play both tracks")?)?;
    let initial = wait_for_peaks(harness, [LOW, HIGH])?;
    choose(harness, false, "Track 0", "Track 1")?;
    let switched = wait_for_peaks(harness, [HIGH, HIGH])?;
    check_observers(harness, &[1])?;
    for id in ["right", "left"] {
        let tree = &mut harness.editor.layout.tree;
        let tile = tree
            .tiles
            .find_pane(&Pane::ExtensionInstance {
                name: NAME.into(),
                id: id.into(),
            })
            .ok_or_else(|| format!("Missing spectrum pane {id}"))?;
        tree.remove_recursively(tile);
        harness.settle(DEFAULT);
        check_observers(harness, if id == "right" { &[1] } else { &[] })?;
    }
    check_temporary_preview(harness)?;
    harness.editor.control.as_mut().unwrap().log.event(
        "spectrum_panes_verified",
        serde_json::json!({"initial": initial, "after_switch": switched}),
    )
}

fn check_temporary_preview(harness: &mut Harness) -> Result<(), String> {
    use super::super::signal_graph::observations::PreviewInput;

    let output = harness
        .text("Output")
        .ok_or("Missing the track output label")?;
    let node = harness
        .shapes()
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Rect(rect) if rect.rect.contains_rect(output) => Some(rect.rect),
            _ => None,
        })
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .ok_or("Missing the track output node")?;
    let color = if harness.ctx.style_of(harness.ctx.theme()).visuals.dark_mode {
        Color32::from_rgb(101, 207, 226)
    } else {
        Color32::from_rgb(0, 105, 131)
    }
    .gamma_multiply(0.6);
    let icon = harness
        .shapes()
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::LineSegment {
                points: [port, icon],
                stroke,
            } if stroke.color == color
                && (port.x - node.right()).abs() < 1.0
                && node.y_range().contains(port.y)
                && icon.x > port.x
                && icon.y < port.y =>
            {
                Some(*icon)
            }
            _ => None,
        })
        .ok_or("Missing the idle track output icon")?;

    harness.frame(DEFAULT, vec![Event::PointerMoved(icon)]);
    if harness.editor.scope_panes.signal_graph_preview.is_some() {
        return Err("Signal Flow requested a preview before its tooltip opened".into());
    }
    let deadline = Instant::now() + Duration::from_secs(4);
    let input = loop {
        harness.frame(DEFAULT, vec![]);
        let graph = harness.editor.signal_graph.as_ref().unwrap();
        if let Some((endpoint, [AudioObservation::Spectrum(feed), ..])) = &graph.audio_preview {
            if let Some(frame) = feed.latest() {
                let track = &graph.tracks[0];
                if endpoint.track_id != track.id
                    || endpoint.node_id.is_some()
                    || endpoint.direction != Direction::Output
                    || endpoint.bus != 0
                    || !frame.bins.iter().any(|bin| bin[0] > -45.0)
                {
                    return Err(
                        "Signal Flow preview did not contain the track output signal".into(),
                    );
                }
                let Some(PreviewInput::Audio(input)) =
                    &harness.editor.scope_panes.signal_graph_preview
                else {
                    return Err("Missing the temporary audio observation".into());
                };
                break input.clone();
            }
        }
        if Instant::now() >= deadline {
            return Err("Signal Flow tooltip did not get live audio".into());
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(15));
    };
    check_observers(harness, &[])?;
    harness.frame(DEFAULT, vec![Event::PointerGone]);
    harness.settle(DEFAULT);
    let scopes = harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .graph_scopes()
        .unwrap();
    if scopes.has_subscription(&input) {
        return Err("Closing the tooltip left its temporary subscription registered".into());
    }
    Ok(())
}

fn check_observers(harness: &Harness, tracks: &[usize]) -> Result<(), String> {
    let graph = harness
        .editor
        .signal_graph
        .as_ref()
        .ok_or("Missing Signal Flow in the spectrum regression")?;
    if graph.audio_observations.len() == tracks.len()
        && tracks.iter().all(|&index| {
            graph.tracks.get(index).is_some_and(|track| {
                matches!(
                    graph
                        .audio_observations
                        .get(&Endpoint {
                            track_id: track.id.clone(),
                            node_id: None,
                            direction: Direction::Output,
                            bus: 0,
                        })
                        .map(Vec::as_slice),
                    Some([repl_extension_api::signal_graph::AudioObservation::Spectrum(_)])
                )
            })
        })
    {
        Ok(())
    } else {
        Err(format!(
            "Expected Signal Flow spectrum observations at tracks {tracks:?}; got {:?}",
            graph.audio_observations.keys().collect::<Vec<_>>()
        ))
    }
}

pub(super) fn choose(
    harness: &mut Harness,
    right: bool,
    from: &str,
    to: &str,
) -> Result<(), String> {
    for text in [from, to] {
        let rect = harness
            .text_rects(text)
            .into_iter()
            .find(|rect| (rect.center().x > DEFAULT.x / 2.0) == right)
            .ok_or_else(|| {
                format!(
                    "{text:?} is not drawn in the {} pane",
                    if right { "right" } else { "left" }
                )
            })?;
        harness.click(rect.center(), PointerButton::Primary);
    }
    Ok(())
}

/// Waits until the left channel of each pane peaks at `expected`, as fractions of its plot
/// width. Returns the drawn peaks.
fn wait_for_peaks(harness: &mut Harness, expected: [f32; 2]) -> Result<[f32; 2], String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.frame(DEFAULT, vec![]);
        let mut peaks = [f32::NAN; 2];
        for clipped in harness.shapes() {
            let Shape::Path(path) = &clipped.shape else {
                continue;
            };
            if path.stroke.color != egui::epaint::ColorMode::Solid(egui::Color32::LIGHT_GREEN) {
                continue;
            }
            // The line is clipped to its plot, which spans 20 Hz to 20 kHz.
            let plot = clipped.clip_rect;
            let Some(peak) = path.points.iter().min_by(|a, b| a.y.total_cmp(&b.y)) else {
                continue;
            };
            // A peak at the floor is silence, not a pitch.
            if peak.y > plot.center().y {
                continue;
            }
            let side = usize::from(plot.center().x > DEFAULT.x / 2.0);
            peaks[side] = (peak.x - plot.left()) / plot.width();
        }
        if peaks
            .iter()
            .zip(expected)
            .all(|(peak, expected)| (peak - expected).abs() < 0.02)
        {
            return Ok(peaks);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "Spectrum peaks {peaks:?}, expected {expected:?} of the plot widths"
            ));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(15));
    }
}
