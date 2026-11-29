//! Two `builtin/spectrum` panes, each showing the spectrum of the input its selector chose.
use super::{
    file,
    harness::{Harness, DEFAULT},
    Pane,
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{self, PointerButton, Shape};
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
]
"#;

/// Where 110 Hz (note 45) and 880 Hz (note 81) lie on the axis: logarithmic from 20 Hz
/// to 1 kHz over the left half.
const LOW: f32 = 0.217_9;
const HIGH: f32 = 0.483_7;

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
    harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .run(script.cell("play both tracks")?)?;
    let initial = wait_for_peaks(harness, [LOW, HIGH])?;
    choose(harness, false, "Track 0", "Track 1")?;
    let switched = wait_for_peaks(harness, [HIGH, HIGH])?;
    harness.editor.control.as_mut().unwrap().log.event(
        "spectrum_panes_verified",
        serde_json::json!({"initial": initial, "after_switch": switched}),
    )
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
