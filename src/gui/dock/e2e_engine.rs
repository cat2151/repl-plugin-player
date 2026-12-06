//! E2E steps that drive the engine borrowed by a [`Harness`]: reach it, call a function cell
//! on it, and let it run while frames are drawn.
use super::harness::{Harness, DEFAULT};
use crate::{control::Control, e2e_script::Script};
use serde_json::Value;
use std::time::{Duration, Instant};

pub(in crate::gui) fn control(harness: &mut Harness) -> Result<&mut Control, String> {
    harness.editor.control.as_mut().ok_or("no engine".into())
}

/// The value of the function cell `title` called with `args`.
pub(in crate::gui) fn call(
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

/// Frames and engine polls (which run the snippet's task) for `ms`.
pub(in crate::gui) fn listen(harness: &mut Harness, ms: u64) -> Result<(), String> {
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
