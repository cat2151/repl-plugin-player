//! A `.js` E2E case run cell by cell beside the GUI's panes, so a cell can ask for what the
//! GUI does at its next frame (`repl.patternSong.play`, `repl.ui.openExtension`). Frames run
//! between cells; a cell titled with the word `listen` returns how many milliseconds of
//! frames to run after it. Its checks, if any, are in the cells.
use super::{
    arpeggiator_regression::{control, listen},
    harness::{Harness, DEFAULT},
};
use crate::{control::Control, e2e_script::Script};
use serde_json::{json, Value};

/// Frames after a cell, so the GUI takes what the cell asked for.
const AFTER_CELL_MS: u64 = 100;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [
        crate::extension::PATTERN_LIST,
        crate::extension::SONG,
        crate::extension::STEP_SEQUENCER,
    ]
    .map(str::to_owned);
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let result = cells(&mut harness, script);
    crate::script_ui::enable(false);
    (harness.editor.control.take().unwrap(), result)
}

fn cells(harness: &mut Harness, script: &Script) -> Result<(), String> {
    control(harness)?.run(&script.lib)?;
    harness.settle(DEFAULT);
    for (title, code) in script.cells() {
        let output = control(harness)?.eval(code, title)?;
        let value = serde_json::from_str(&output).unwrap_or(Value::String(output));
        let case = "gui-cells";
        let event = json!({"case": case, "title": title, "value": value});
        control(harness)?.log.event("e2e_cell", event)?;
        let listening = title.split_whitespace().any(|w| w == "listen");
        let ms = match listening {
            true => (value.as_f64()).ok_or(format!("{title}: no milliseconds: {value}"))? as u64,
            false => AFTER_CELL_MS,
        };
        listen(harness, ms)?;
    }
    Ok(())
}
