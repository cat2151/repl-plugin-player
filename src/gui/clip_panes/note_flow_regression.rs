//! Two `builtin/note-flow` panes, each following the track a script or its selector chose.
use crate::gui::dock::{
    file,
    harness::{Harness, DEFAULT},
    Pane,
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{self, epaint::Shape, PointerButton, Rect};
use std::{
    ops::RangeInclusive,
    time::{Duration, Instant},
};

const NAME: &str = "builtin/note-flow";

const LAYOUT: &str = r#"
[root]
column = [
  { height = 1, tabs = [
    { view = "main", active = true },
    { column = [
      { height = 4, view = "builtin/note-flow", instance = "left" },
      { height = 1, view = "log" },
    ] },
  ] },
  { height = 2, tabs = [
    { view = "editor", active = true },
    { view = "console" },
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
    let control = harness.editor.control.as_mut().unwrap();
    control.run(script.cell("prepare tracks")?)?;
    harness.editor.refresh_timeline();
    if !harness.editor.timeline_error.is_empty() {
        return Err(harness.editor.timeline_error.clone());
    }
    let control = harness.editor.control.as_mut().unwrap();
    control.run(script.cell("open panes")?)?;
    harness.settle(DEFAULT);
    for id in ["left", "right"] {
        let pane = Pane::ExtensionInstance {
            name: NAME.into(),
            id: id.into(),
        };
        if !harness.in_tree(&pane) {
            return Err(format!("The {id} note flow is absent from the dock"));
        }
    }
    // Half notes against eighths: about four times as wide.
    let initial = wait_for_ratio(harness, 3.0..=6.0)?;
    choose(harness, "Track 0", "Track 1")?;
    let switched = wait_for_ratio(harness, 0.8..=1.25)?;
    choose(harness, "Track 1", "—")?;
    let cleared = wait_for_widths(harness, |[left, right]| left == 0.0 && right > 0.0)?;
    harness.editor.control.as_mut().unwrap().log.event(
        "note_flow_panes_verified",
        serde_json::json!({"initial": initial, "after_switch": switched, "after_clear": cleared}),
    )
}

/// Picks `to` in the left pane's track selector, now showing `from`.
fn choose(harness: &mut Harness, from: &str, to: &str) -> Result<(), String> {
    for text in [from, to] {
        let rect = harness
            .text_rects(text)
            .into_iter()
            .find(|rect| rect.center().x < DEFAULT.x / 2.0)
            .ok_or_else(|| format!("{text:?} is not drawn in the left note flow"))?;
        harness.click(rect.center(), PointerButton::Primary);
    }
    Ok(())
}

fn wait_for_ratio(harness: &mut Harness, ratio: RangeInclusive<f32>) -> Result<[f32; 2], String> {
    wait_for_widths(harness, |[left, right]| {
        right > 0.0 && ratio.contains(&(left / right))
    })
    .map_err(|error| format!("{error}; expected a left/right ratio in {ratio:?}"))
}

/// The widest note of each half once `done` accepts them, while the loop plays.
fn wait_for_widths(
    harness: &mut Harness,
    done: impl Fn([f32; 2]) -> bool,
) -> Result<[f32; 2], String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        let mut widest = [0.0_f32; 2];
        for rect in note_rects(harness) {
            let side = usize::from(rect.center().x > DEFAULT.x / 2.0);
            widest[side] = widest[side].max(rect.width());
        }
        if done(widest) {
            return Ok(widest);
        }
        if Instant::now() >= deadline {
            return Err(format!("Unexpected note flow note widths {widest:?}"));
        }
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Filled rectangles in a saturated color with the note's corner radius.
fn note_rects(harness: &Harness) -> Vec<Rect> {
    let mut found = Vec::new();
    for clipped in harness.shapes() {
        let Shape::Rect(rect) = &clipped.shape else {
            continue;
        };
        let [r, g, b, _] = rect.fill.to_array();
        let saturated = r.max(g).max(b) - r.min(g).min(b) > 40;
        if saturated && rect.corner_radius == egui::CornerRadius::same(2) {
            found.push(rect.rect);
        }
    }
    found
}
