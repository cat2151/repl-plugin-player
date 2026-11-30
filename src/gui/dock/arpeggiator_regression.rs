//! `--e2e arpeggiator-pane`: a project holding a song is saved and loaded, then the built-in
//! `try-arpeggiator` runs as a picked snippet. Its pane goes into the tree by its button,
//! it plays the loaded track's own instrument, every choice picked in the docked tab
//! changes the notes reaching that instrument on their grid, and the tab's × stops it.
//! The test-owned cells are `tests/e2e/arpeggiator-pane.js`.
use super::{
    harness::{Harness, DEFAULT},
    Pane,
};
use crate::{control::Control, e2e_script::Script, script_ui::Widget, snippets::Library};
use eframe::egui::{self, PointerButton, Pos2, Rect, Shape};
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{Duration, Instant},
};

const SNIPPET: &str = "try-arpeggiator";
const ID: &str = "arpeggiator";
const CASE: &str = "arpeggiator-pane";

/// Borrows the ready `app` as the editor's engine and hands it back.
pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    crate::script_ui::enable(true);
    let mut harness = Harness::new();
    harness.editor.control = Some(app);
    let project = std::env::temp_dir().join(format!("rpp-{CASE}-{}.uapmdz", std::process::id()));
    let result = check(&mut harness, script, &project);
    let _ = std::fs::remove_file(&project);
    crate::script_ui::enable(false);
    let app = harness
        .editor
        .control
        .take()
        .expect("the engine stays in the editor");
    (app, result)
}

pub(super) fn control(harness: &mut Harness) -> Result<&mut Control, String> {
    harness.editor.control.as_mut().ok_or("no engine".into())
}

/// The value of the function cell `title` called with `args`.
pub(super) fn call(
    harness: &mut Harness,
    script: &Script,
    title: &str,
    args: &Value,
) -> Result<Value, String> {
    let code = script.call(title, args)?;
    let output = control(harness)?.eval(&code, title)?;
    if output == "undefined" {
        return Ok(Value::Null);
    }
    serde_json::from_str(&output).map_err(|e| format!("{title}: {e}: {output}"))
}

fn record(harness: &mut Harness, title: &str, value: &Value) -> Result<(), String> {
    control(harness)?.log.event(
        "e2e_cell",
        json!({"case": CASE, "title": title, "value": value}),
    )
}

/// Frames and engine polls (which run the snippet's task) for `ms`.
pub(super) fn listen(harness: &mut Harness, ms: u64) -> Result<(), String> {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        let app = control(harness)?;
        app.pump_cli_messages()?;
        app.poll()?;
        harness.frame(DEFAULT, vec![]);
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}

/// The `check` cell's result once it stops waiting for enough onsets.
fn checked(harness: &mut Harness, script: &Script, args: Value) -> Result<Value, String> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        listen(harness, 250)?;
        let value = call(harness, script, "check", &args)?;
        if value.get("pending").is_none() {
            record(harness, "check", &value)?;
            return Ok(value);
        }
        if Instant::now() > deadline {
            return Err(format!("{} after {args}", value["pending"]));
        }
    }
}

pub(super) fn select(harness: &mut Harness) -> Result<(), String> {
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

fn pane_rect(harness: &Harness) -> Result<Rect, String> {
    let tiles = &harness.editor.layout.tree.tiles;
    tiles
        .find_pane(&Pane::Script(ID.into()))
        .and_then(|tile| tiles.rect(tile))
        .ok_or("the arpeggiator tab has no rect".into())
}

/// Drawn, unclipped texts equal to `needle`.
fn visible(harness: &Harness, needle: &str) -> Vec<Rect> {
    fn find(shape: &Shape, clip: Rect, needle: &str, found: &mut Vec<Rect>) {
        match shape {
            Shape::Text(text) if text.galley.text() == needle => {
                let rect = Rect::from_min_size(text.pos, text.galley.size());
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

/// The vertical band of the widget's row in the pane: from its label to the next one.
fn band(harness: &Harness, widgets: &[Widget], index: usize) -> Result<(f32, f32), String> {
    let pane = pane_rect(harness)?;
    let top = |label: &str| {
        visible(harness, label)
            .into_iter()
            .find(|rect| pane.contains(rect.center()))
            .map(|rect| rect.top() - 4.0)
    };
    let start = top(&widgets[index].label).ok_or(format!(
        "{:?} is not drawn in the tab",
        widgets[index].label
    ))?;
    let end = widgets
        .get(index + 1)
        .and_then(|next| top(&next.label))
        .unwrap_or(pane.bottom());
    Ok((start, end))
}

fn in_band(rect: &Rect, (start, end): (f32, f32)) -> bool {
    rect.top() >= start && rect.top() < end
}

/// Picks option `target`, or in a dropdown that does not show it the first other option
/// it shows; returns the index picked.
fn pick(harness: &mut Harness, index: usize, target: usize) -> Result<usize, String> {
    let window = crate::script_ui::snapshot()
        .into_iter()
        .find(|window| window.id == ID)
        .ok_or("the arpeggiator pane is gone")?;
    let widget = &window.widgets[index];
    let row = band(harness, &window.widgets, index)?;
    let in_row = |harness: &Harness, text: &str| {
        visible(harness, text)
            .into_iter()
            .find(|rect| in_band(rect, row))
            .ok_or(format!("{text:?} is not drawn in the {} row", widget.id))
    };
    if widget.segmented {
        let rect = in_row(harness, &widget.options[target])?;
        harness.click(rect.center(), PointerButton::Primary);
        return Ok(target);
    }
    let selected = in_row(harness, &widget.options[widget.value])?;
    harness.click(selected.center(), PointerButton::Primary);
    let distance = |rect: &Rect| rect.center().distance(selected.center());
    // `target` if the dropdown shows it without scrolling.
    let others = (0..widget.options.len()).filter(|&option| option != widget.value);
    let item = std::iter::once(target).chain(others).find_map(|option| {
        let rect = visible(harness, &widget.options[option])
            .into_iter()
            .filter(|rect| !in_band(rect, row))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
        Some((option, rect.center()))
    });
    let (option, at): (usize, Pos2) =
        item.ok_or(format!("the {} dropdown shows no other option", widget.id))?;
    harness.click(at, PointerButton::Primary);
    Ok(option)
}

fn check(harness: &mut Harness, script: &Script, project: &Path) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    let song = call(harness, script, "song", &json!({}))?;
    record(harness, "song", &song)?;
    let path = json!({"path": project.to_string_lossy()});
    call(harness, script, "save and load project", &path)?;
    let before = call(harness, script, "plugins", &json!({}))?;
    select(harness)?;
    let pane = Pane::Script(ID.into());
    if !harness.editor.layout.floating_panes().contains(&pane) {
        return Err("the snippet opened no pane in its own window".into());
    }
    harness.dock()?;
    if !harness.in_tree(&pane) {
        return Err("its button did not dock the arpeggiator pane".into());
    }
    let playing = call(
        harness,
        script,
        "existing instrument",
        &json!({"before": before}),
    )?;
    record(harness, "existing instrument", &playing)?;
    let mut picks = vec![checked(
        harness,
        script,
        json!({"widget": null, "index": null, "mark": 0}),
    )?];
    let widgets = crate::script_ui::snapshot()
        .into_iter()
        .find(|window| window.id == ID)
        .ok_or("the arpeggiator pane is gone")?
        .widgets;
    for (index, widget) in widgets.iter().enumerate() {
        // Every type and base, the progression among them; the loop to the other and back;
        // one other option of the rest.
        let times = match widget.id.as_str() {
            "type" | "base" => widget.options.len() - 1,
            "loop" => widget.options.len(),
            _ => 1,
        };
        for _ in 0..times {
            let current = crate::script_ui::snapshot()
                .into_iter()
                .find(|window| window.id == ID)
                .ok_or("the arpeggiator pane is gone")?
                .widgets[index]
                .value;
            let mark = call(harness, script, "mark", &json!({}))?;
            let picked = pick(harness, index, (current + 1) % widget.options.len())?;
            let args = json!({"widget": widget.id, "index": picked, "mark": mark});
            picks.push(checked(harness, script, args)?);
        }
    }
    let tab = harness
        .text(crate::i18n::t("arp_title"))
        .ok_or("no tab of the arpeggiator pane")?;
    // The tab's × sits right of its title.
    harness.click(
        egui::pos2(tab.right() + 10.0, tab.center().y),
        PointerButton::Primary,
    );
    listen(harness, 300)?;
    if harness.in_tree(&pane) || !crate::script_ui::snapshot().is_empty() {
        return Err("the tab's × did not close the arpeggiator pane".into());
    }
    let closed = call(harness, script, "closed", &json!({}))?;
    record(harness, "closed", &closed)?;
    control(harness)?.log.event(
        "arpeggiator_pane_verified",
        json!({"instrument": playing, "picks": picks}),
    )
}
