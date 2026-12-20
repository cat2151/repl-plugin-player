//! `patch-select-time`: how long each way to select a patch holds the UI, by what the app is
//! doing then. Each selection is one `patch_select_step` in the log, after the `patch_select`
//! line the app wrote for it.
//!
//! `REPL_PATCH_SELECT` holds the steps to run in this process as JSON
//! ([`Step`]); without it, a short run of every operation. Only the first step of a process
//! can meet the startup, so `scripts/patch-select-time.py` starts one process per measurement.
//! Cells: `tests/e2e/patch-select-time.js`.
use crate::{browser_change_e2e, control::Control, e2e_script::Script};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const SURGE: &str = "org.surge-synth-team.surge-xt";

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Step {
    /// `use`, `change`, `easy`, `node`, `random`, `pad`, `container`, or `prepare`, which
    /// only makes the state a browser would hand over.
    operation: String,
    /// What the app is doing: `now` waits for nothing, `quiet` for the catalogs to be read,
    /// `reload` begins a reload of the patch catalog, `scan` the plugin scan of an idle GUI.
    /// `uncached` takes the patch's samples out of the file cache first, then is `quiet`.
    when: String,
    plugin: String,
    plugin_id: String,
    patch: String,
}

fn usual() -> Vec<Step> {
    let step = |operation: &str, when: &str, patch: &str| Step {
        operation: operation.into(),
        when: when.into(),
        plugin: "Surge XT".into(),
        plugin_id: SURGE.into(),
        patch: patch.into(),
    };
    let (saw, bass) = (
        "patches_factory/Templates/Init Saw.fxp",
        "patches_factory/Basses/Attacky.fxp",
    );
    vec![
        step("use", "now", bass),
        step("change", "quiet", saw),
        step("easy", "quiet", bass),
        step("node", "quiet", saw),
        step("random", "reload", bass),
        step("container", "quiet", "initSaw"),
        step("pad", "quiet", saw),
        step("pad", "quiet", bass),
        step("use", "scan", saw),
        // From the plugin list the scan put in place.
        step("container", "quiet", "initSaw"),
    ]
}

/// The state a browser hands over for the patch. Making it loads the plugin and may read the
/// samples, so it is kept for the later processes.
fn state(step: &Step) -> Result<Vec<u8>, String> {
    use sha2::{Digest, Sha256};
    let name: String = Sha256::digest(format!("{}\n{}", step.plugin_id, step.patch))[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let file: PathBuf = std::env::temp_dir().join(format!("repl-e2e-patch-select-{name}.bin"));
    if let Ok(state) = std::fs::read(&file) {
        return Ok(state);
    }
    let reference = crate::patch_state::patch_reference("CLAP", &step.plugin_id, &step.patch)?;
    let made = crate::patch_state::state_file(reference)
        .or_else(|_| crate::e2e::patch_state_file(&step.plugin_id, &step.patch))?;
    let state = std::fs::read(made).map_err(|e| e.to_string())?;
    std::fs::write(&file, &state).map_err(|e| e.to_string())?;
    Ok(state)
}

fn pump(app: &mut Control, time: Duration) -> Result<(), String> {
    let until = Instant::now() + time;
    while Instant::now() < until {
        crate::frame_monitor::beat();
        app.poll()?;
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

fn settle(app: &mut Control, script: &Script, step: &Step) -> Result<(), String> {
    let when = step.when.as_str();
    match when {
        "now" => Ok(()),
        "quiet" | "reload" | "uncached" => {
            while app.eval(script.cell("catalogs ready")?, "catalogs ready")? != "true" {
                pump(app, Duration::from_millis(20))?;
            }
            if when == "reload" {
                app.eval("repl.reloadPatchCatalog()", "reload")?;
            }
            if when == "uncached" {
                crate::patch_state::uncache_samples("CLAP", &step.plugin_id, &step.patch)?;
            }
            Ok(())
        }
        "scan" => {
            // The GUI begins the scan after two seconds without input.
            let until = Instant::now() + Duration::from_millis(2200);
            while Instant::now() < until {
                app.refresh_catalog_when_idle(false)?;
                pump(app, Duration::from_millis(5))?;
            }
            Ok(())
        }
        other => Err(format!("Unknown time of a step: {other}")),
    }
}

/// What the Signal Flow hands to its script for the patch on track 0's instrument.
fn node(app: &mut Control, script: &Script, step: &Step) -> Result<Value, String> {
    let file = std::env::temp_dir().join("repl-e2e-patch-select-node.bin");
    std::fs::write(&file, state(step)?).map_err(|e| e.to_string())?;
    let instance = crate::e2e::instrument(app, script)?;
    let track = app.eval(script.cell("track id")?, "track id")?;
    let track: Value = serde_json::from_str(&track).map_err(|e| e.to_string())?;
    let current = app.eval(script.cell("plugin id")?, "plugin id")?;
    let replacement = (current
        != serde_json::to_string(&step.plugin_id).map_err(|e| e.to_string())?)
    .then(|| json!({"format":"CLAP", "id":step.plugin_id, "name":step.plugin}));
    Ok(
        json!({"instance":instance, "plugin":step.plugin_id, "file":file,
        "patch":{"label":step.patch, "path":step.patch}, "trackId":track,
        "master":false, "replacement":replacement}),
    )
}

fn select(app: &mut Control, script: &Script, step: &Step, node: &Value) -> Result<(), String> {
    let arguments = json!({"plugin":step.plugin, "pluginId":step.plugin_id, "patch":step.patch});
    let call = |title: &str| script.call(title, &arguments);
    match step.operation.as_str() {
        "use" | "change" | "easy" | "random" => {
            app.eval(&call(&step.operation)?, &step.operation)?;
        }
        "node" => {
            crate::gui::signal_graph::eval_preset(app, node)?;
        }
        "container" => {
            let root = crate::resources::source_root().ok_or("No source tree")?;
            let file = root.join("src/pattern-container.js");
            let code = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
            let kind = json!({"kind":step.patch});
            app.eval(&format!("({code}).create({kind})"), "container")?;
        }
        "pad" => {
            // As in the GUI, the task of the pads takes the click between two evaluations.
            pump(app, Duration::from_millis(1000))?;
            app.eval(script.cell("pad answered")?, "pad answered")?;
        }
        "prepare" => {
            state(step)?;
        }
        other => return Err(format!("Unknown operation: {other}")),
    }
    Ok(())
}

pub fn run(app: &mut Control, script: &Script) -> Result<(), String> {
    let steps = match std::env::var("REPL_PATCH_SELECT") {
        Ok(steps) => serde_json::from_str(&steps).map_err(|e| e.to_string())?,
        Err(_) => usual(),
    };
    browser_change_e2e::use_stand_in();
    crate::script_ui::enable(true);
    app.eval(script.cell("watch the reading")?, "watch the reading")?;
    for step in steps {
        let arguments =
            json!({"plugin":step.plugin, "pluginId":step.plugin_id, "patch":step.patch});
        // Asked first, as the asking would use up the time the step is measured in.
        let mut asked = Value::Null;
        match step.operation.as_str() {
            "change" | "easy" => browser_change_e2e::offer(
                (&step.plugin, &step.plugin_id),
                &step.patch,
                state(&step)?,
            ),
            "node" => asked = node(app, script, &step)?,
            "pad" => {
                app.eval(&script.call("open pads", &arguments)?, "open pads")?;
            }
            _ => {}
        }
        app.eval(script.cell("forget the reading")?, "forget the reading")?;
        settle(app, script, &step)?;
        if step.operation == "pad" {
            app.eval("patchSelect.click()", "click a pad")?;
        }
        crate::frame_monitor::beat();
        let start = Instant::now();
        let selected = select(app, script, &step, &asked);
        let took = start.elapsed();
        crate::frame_monitor::beat();
        let reading = app.eval(script.cell("reading")?, "reading")?;
        let reading: Value = serde_json::from_str(&reading).map_err(|e| e.to_string())?;
        app.log.event(
            "patch_select_step",
            json!({"operation":step.operation, "when":step.when, "pluginId":step.plugin_id,
                "patch":step.patch, "ms":took.as_secs_f64() * 1000.0, "reading":reading,
                "error":selected.as_ref().err()}),
        )?;
        selected?;
        // What the plugin still does on this thread belongs to no later step.
        pump(app, Duration::from_millis(500))?;
        // The app takes the new plugin list, and the steps after this one use it.
        while app.refreshing() {
            pump(app, Duration::from_millis(20))?;
        }
    }
    app.eval(script.cell("close pads")?, "close pads")?;
    crate::script_ui::enable(false);
    Ok(())
}
