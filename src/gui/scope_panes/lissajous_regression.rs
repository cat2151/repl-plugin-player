//! Two `builtin/lissajous` panes, each drawing the stereo window of the input its selector
//! chose. Init Saw is mono, so each line is vertical; its pitch shows as the number of
//! cycles in the 50 ms window.
use super::spectrum_regression::choose;
use crate::gui::dock::{
    file,
    harness::{Harness, DEFAULT},
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{self, Shape};
use std::time::{Duration, Instant};

const NAME: &str = "builtin/lissajous";

const LAYOUT: &str = r#"
[root]
column = [
  { height = 1, tabs = [
    { view = "main", active = true },
    { column = [
      { height = 4, view = "builtin/lissajous", instance = "left" },
      { height = 1, view = "log" },
    ] },
  ] },
  { height = 2, tabs = [
    { view = "editor", active = true },
    { view = "console" },
  ] },
]
"#;

/// Cycles of 110 Hz (note 45) and 880 Hz (note 81) in 50 ms, with room for a partial cycle.
const LOW: std::ops::RangeInclusive<usize> = 4..=8;
const HIGH: std::ops::RangeInclusive<usize> = 40..=48;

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
    let right = crate::gui::dock::Pane::ExtensionInstance {
        name: NAME.into(),
        id: "right".into(),
    };
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    if !harness.in_tree(&right) {
        return Err("The second Lissajous is absent from the dock".into());
    }
    choose(harness, false, "Select input", "Track 0")?;
    choose(harness, true, "Select input", "Track 1")?;
    harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .run(script.cell("play both tracks")?)?;
    let initial = wait_for_cycles(harness, [LOW, HIGH])?;
    choose(harness, false, "Track 0", "Track 1")?;
    let switched = wait_for_cycles(harness, [HIGH, HIGH])?;
    harness.editor.control.as_mut().unwrap().log.event(
        "lissajous_panes_verified",
        serde_json::json!({"initial": initial, "after_switch": switched}),
    )
}

/// Waits until each pane's line rises through its center a number of times in `expected`.
/// Returns the drawn counts.
fn wait_for_cycles(
    harness: &mut Harness,
    expected: [std::ops::RangeInclusive<usize>; 2],
) -> Result<[usize; 2], String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.frame(DEFAULT, vec![]);
        let mut cycles = [0; 2];
        for clipped in harness.shapes() {
            let Shape::Path(path) = &clipped.shape else {
                continue;
            };
            if path.stroke.color != egui::epaint::ColorMode::Solid(egui::Color32::LIGHT_GREEN) {
                continue;
            }
            // The plot is centered in the pane, whose rect clips the line.
            let pane = clipped.clip_rect;
            let side = usize::from(pane.center().x > DEFAULT.x / 2.0);
            cycles[side] = rises(&path.points, pane.center().y, pane.height() * 0.05);
        }
        if cycles
            .iter()
            .zip(&expected)
            .all(|(cycles, expected)| expected.contains(cycles))
        {
            return Ok(cycles);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "Lissajous cycles {cycles:?}, expected {expected:?}"
            ));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// How often the points go from below `center - margin` to above `center + margin`
/// (screen y grows downward).
fn rises(points: &[egui::Pos2], center: f32, margin: f32) -> usize {
    let mut below = false;
    let mut count = 0;
    for point in points {
        if point.y > center + margin {
            below = true;
        } else if below && point.y < center - margin {
            below = false;
            count += 1;
        }
    }
    count
}
