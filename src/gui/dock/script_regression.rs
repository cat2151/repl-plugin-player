//! `--e2e dock-script-ui`: a `repl.ui` window starts in its own window, goes into the
//! tree by its button, moves the real plugin parameter by its slider and picks its
//! choices by click and by the wheel over the closed dropdown (read back by
//! `repl.ui.poll`; the wheel there does not scroll the tab) as a tab, goes back out by
//! the tab menu, and is gone after `repl.ui.close` and after its tab's ×.
//! The test-owned cells are `tests/e2e/dock-script-ui.js`.
use super::{
    Pane,
    harness::{DEFAULT, Harness},
};
use crate::{
    control::Control,
    e2e_script::Script,
    script_ui::{Binding, Parameters},
};
use eframe::egui::{self, PointerButton};

const ID: &str = "e2e-dock";

/// Borrows the ready `app` as the editor's engine and hands it back.
pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    crate::script_ui::enable(true);
    let mut harness = Harness::new();
    harness.editor.control = Some(app);
    let result = check(&mut harness, script);
    crate::script_ui::enable(false);
    let app = harness
        .editor
        .control
        .take()
        .expect("the engine stays in the editor");
    (app, result)
}

fn control(harness: &mut Harness) -> Result<&mut Control, String> {
    harness.editor.control.as_mut().ok_or("no engine".into())
}

/// Where the script pane is: in the tree, in its own window, both or neither.
fn place(harness: &Harness) -> (bool, bool) {
    let pane = Pane::Script(ID.into());
    let floating = harness.editor.layout.floating_panes().contains(&pane);
    (harness.in_tree(&pane), floating)
}

fn open(harness: &mut Harness, script: &Script) -> Result<(), String> {
    control(harness)?.run(script.cell("open")?)?;
    harness.settle(DEFAULT);
    if place(harness) != (false, true) {
        return Err(format!(
            "a new window is not in its own window: {:?}",
            place(harness)
        ));
    }
    Ok(())
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    harness.settle(DEFAULT);
    open(harness, script)?;
    let window = egui::Id::unique(Pane::Script(ID.into()).viewport());
    let area = harness.ctx.memory(|memory| memory.area_rect(window));
    if !area.is_some_and(|rect| rect.width() > 0.0 && rect.height() > 0.0) {
        return Err(format!(
            "the script window's own window is not drawn: {area:?}"
        ));
    }
    harness.dock()?;
    if place(harness) != (true, false) {
        return Err(format!(
            "its button did not dock the window: {:?}",
            place(harness)
        ));
    }
    harness.heighten(&Pane::Script(ID.into()))?;
    let (binding, original) = slider(harness)?;
    let result = drag(harness, script, &binding, original);
    let restored = control(harness)?.set(&binding, original);
    result.and(restored)
}

/// The slider's binding and the parameter's value before the drag.
fn slider(harness: &mut Harness) -> Result<(Binding, f64), String> {
    let window = crate::script_ui::snapshot()
        .into_iter()
        .find(|window| window.id == ID)
        .ok_or("the open cell registered no window")?;
    let binding = window.widgets[0].binding.clone().ok_or("no binding")?;
    let value = control(harness)?.parameter(&binding)?.value;
    Ok((binding, value))
}

fn poll(harness: &mut Harness, script: &Script) -> Result<serde_json::Value, String> {
    let polled = control(harness)?.eval(script.cell("poll")?, "E2E choice poll")?;
    serde_json::from_str(&polled).map_err(|e| e.to_string())
}

/// One wheel notch over `text`, then the frames its smoothed scroll takes; the top of
/// the choice's label after them.
fn wheel(harness: &mut Harness, text: &str, y: f32) -> Result<f32, String> {
    let at = harness
        .text(text)
        .ok_or(format!("{text:?} is not drawn"))?
        .center();
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, y),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    };
    harness.frame(DEFAULT, vec![egui::Event::PointerMoved(at), wheel]);
    for _ in 0..30 {
        harness.frame(DEFAULT, vec![]);
    }
    Ok(harness
        .text("e2e-key")
        .ok_or("the choice is not drawn")?
        .top())
}

/// Picks the segmented option and a dropdown item in the tab by click, steps the closed
/// dropdown back and forth by the wheel, and `repl.ui.poll` reports them. The tab is
/// taller than it shows: the wheel down over the dropdown leaves its scroll alone, and
/// over a label scrolls it.
fn pick(harness: &mut Harness, script: &Script) -> Result<serde_json::Value, String> {
    for text in ["e2e-down", "e2e-c", "e2e-e"] {
        harness.click_text(text, PointerButton::Primary)?;
    }
    let expect = |polled: serde_json::Value, key: u64| {
        let expected = serde_json::json!({"open": true, "values": {"key": key, "type": 1}});
        if polled == expected {
            Ok(polled)
        } else {
            Err(format!("the tab's choices polled {polled}, not {expected}"))
        }
    };
    let top = harness
        .text("e2e-key")
        .ok_or("the choice is not drawn")?
        .top();
    wheel(harness, "e2e-e", 1.0)?;
    expect(poll(harness, script)?, 1)?;
    let after_dropdown = wheel(harness, "e2e-d", -1.0)?;
    let polled = expect(poll(harness, script)?, 2)?;
    if after_dropdown != top {
        return Err(format!(
            "the wheel over the dropdown scrolled the tab: {top} -> {after_dropdown}"
        ));
    }
    let after_label = wheel(harness, "e2e-filler 0", -1.0)?;
    if after_label >= top {
        return Err(format!(
            "the wheel over a label did not scroll the tab: {top} -> {after_label}"
        ));
    }
    expect(poll(harness, script)?, 2)?;
    Ok(serde_json::json!({
        "polled": polled, "top": top, "afterDropdown": after_dropdown, "afterLabel": after_label
    }))
}

fn drag(
    harness: &mut Harness,
    script: &Script,
    binding: &Binding,
    original: f64,
) -> Result<(), String> {
    let label = crate::script_ui::snapshot()[0].widgets[0].label.clone();
    let label = harness
        .text(&label)
        .ok_or("the docked tab does not draw its slider")?;
    let tiles = &harness.editor.layout.tree.tiles;
    let pane = tiles
        .find_pane(&Pane::Script(ID.into()))
        .and_then(|tile| tiles.rect(tile))
        .ok_or("the script tab has no rect")?;
    // The slider's rail starts at the pane's left, inside the panel frame's margin.
    harness.click(
        egui::pos2(pane.left() + 8.0 + 65.0, label.center().y),
        PointerButton::Primary,
    );
    let changed = control(harness)?.parameter(binding)?.value;
    if (changed - original).abs() < 1e-8 {
        return Err("the tab's slider did not change the plugin parameter".into());
    }
    let picked = pick(harness, script)?;
    harness.float(&Pane::Script(ID.into()))?;
    if place(harness) != (false, true) {
        return Err(format!(
            "the tab menu did not float the window: {:?}",
            place(harness)
        ));
    }
    control(harness)?.run(script.cell("close")?)?;
    harness.settle(DEFAULT);
    if place(harness) != (false, false) || harness.text(crate::i18n::t("pane_dock")).is_some() {
        return Err("repl.ui.close left the window's own window".into());
    }
    open(harness, script)?;
    harness.dock()?;
    let tab = harness.text("E2E dock").ok_or("no tab of the window")?;
    // The tab's × sits right of its title.
    harness.click(
        egui::pos2(tab.right() + 10.0, tab.center().y),
        PointerButton::Primary,
    );
    if place(harness) != (false, false) || !crate::script_ui::snapshot().is_empty() {
        return Err(format!(
            "the tab's × did not close the window: {:?}",
            place(harness)
        ));
    }
    control(harness)?.log.event(
        "dock_script_ui_acceptance",
        serde_json::json!({"original": original, "pointerValue": changed, "picked": picked}),
    )
}
