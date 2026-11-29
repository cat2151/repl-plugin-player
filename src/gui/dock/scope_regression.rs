use super::{
    file,
    harness::{Harness, DEFAULT},
    Pane,
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{self, PointerButton, Shape};
use std::{
    ops::RangeInclusive,
    time::{Duration, Instant},
};

const NAME: &str = "builtin/scope";
#[path = "../../../patches/uapmd/node-scope/regression.rs"]
mod delay;
pub(crate) use delay::run as run_delay;

const LAYOUT: &str = r#"
[root]
column = [
  { height = 1, tabs = [
    { view = "main", active = true },
    { column = [
      { height = 4, view = "builtin/scope", instance = "left" },
      { height = 1, view = "log" },
    ] },
  ] },
  { height = 2, tabs = [
    { view = "editor", active = true },
    { view = "scope" }, { view = "console" }, { view = "reference" },
  ] },
]
"#;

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
    let left = Pane::ExtensionInstance {
        name: NAME.into(),
        id: "left".into(),
    };
    let right = Pane::ExtensionInstance {
        name: NAME.into(),
        id: "right".into(),
    };
    for _ in 0..2 {
        harness
            .editor
            .control
            .as_mut()
            .unwrap()
            .run(script.cell("open second pane")?)?;
        harness.settle(DEFAULT);
    }
    if !harness.in_tree(&left) || !harness.in_tree(&right) {
        return Err("The two scope instances are absent from the dock".into());
    }
    if harness.text_rects("Oscilloscope · right").len() != 1 {
        return Err("Reopening a named scope duplicated its pane".into());
    }
    harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .run(script.cell("prepare tracks")?)?;
    harness.editor.refresh_timeline();
    if !harness.editor.timeline_error.is_empty() {
        return Err(harness.editor.timeline_error.clone());
    }
    harness.settle(DEFAULT);
    choose(harness, false, "Select input", "Track 0")?;
    choose(harness, true, "Select input", "Track 1")?;
    harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .run(script.cell("play both tracks")?)?;
    let initial = wait_for_curves(harness, 1..=4)?;

    choose(harness, false, "Track 0", "Track 1")?;
    let changed = wait_for_curves(harness, 13..=23)?;

    choose(harness, false, "Track 1", "—")?;
    let cleared = wait_for_curves(harness, 0..=0)?;

    harness.float(&left)?;
    if harness.in_tree(&left) || !harness.in_tree(&right) {
        return Err("Floating one scope moved the other scope".into());
    }
    harness.dock()?;
    if !harness.in_tree(&left) || !harness.in_tree(&right) {
        return Err("The floated scope did not return to the tree".into());
    }
    harness.editor.control.as_mut().unwrap().log.event(
        "scope_panes_verified",
        serde_json::json!({"initial": initial, "after_switch": changed, "after_clear": cleared}),
    )
}

fn choose(harness: &mut Harness, right: bool, from: &str, to: &str) -> Result<(), String> {
    for text in [from, to] {
        let rect = harness
            .text_rects(text)
            .into_iter()
            .find(|rect| (rect.center().x > DEFAULT.x / 2.0) == right)
            .ok_or_else(|| {
                format!(
                    "{text:?} is not drawn in the {} scope",
                    if right { "right" } else { "left" }
                )
            })?;
        harness.click(rect.center(), PointerButton::Primary);
    }
    Ok(())
}

fn wait_for_curves(
    harness: &mut Harness,
    left_expected: RangeInclusive<usize>,
) -> Result<[usize; 2], String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.frame(DEFAULT, vec![]);
        let mut crossings = [0; 2];
        for clipped in harness.shapes() {
            let Shape::Path(path) = &clipped.shape else {
                continue;
            };
            if path.stroke.color != egui::epaint::ColorMode::Solid(egui::Color32::LIGHT_GREEN)
                || path.points.len() < 100
            {
                continue;
            }
            let min = path
                .points
                .iter()
                .map(|p| p.y)
                .fold(f32::INFINITY, f32::min);
            let max = path
                .points
                .iter()
                .map(|p| p.y)
                .fold(f32::NEG_INFINITY, f32::max);
            let side = usize::from(path.points[0].x > DEFAULT.x / 2.0);
            if max - min > 2.0 {
                let center = (min + max) / 2.0;
                crossings[side] = path
                    .points
                    .windows(2)
                    .filter(|pair| pair[0].y <= center && pair[1].y > center)
                    .count();
            }
        }
        let [left, right] = crossings;
        if left_expected.contains(&left) && (13..=23).contains(&right) {
            return Ok(crossings);
        }
        if Instant::now() >= deadline {
            return Err(format!("Unexpected scope waveform crossings {crossings:?}, expected {left_expected:?} on the left and 13..=23 on the right"));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(15));
    }
}
