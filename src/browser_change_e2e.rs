//! The browsers that change a track at once, against a stand-in player that
//! offers real states: `patch.js` and `effect.js` `change` leave the chosen
//! preset on the track after the browser closes, open the browser of their kind,
//! and write the last preset's cell unless opened with `cell:false`; the effect
//! cell restores the preset when run. The easy layer's `changePatch` and
//! `changeEffect` write no cell.
//! Test-owned cells: `tests/e2e/browser-change.js`.
use crate::{
    control::Control,
    e2e_script::Script,
    host::PluginKey,
    patch_browser::Link,
    resident_ipc::{self, Open, Selected, ToEditor, ToPlayer},
};
use serde_json::{Value, json};
use std::{collections::VecDeque, path::Path, process::Child, sync::Mutex};

const DEXED: (&str, &str) = ("Dexed", "com.digital-suburban.dexed");
const LAVITAR: &str = "SynprezFM/SynprezFM_14.syx/09 Lavitar";
const SURGE: (&str, &str) = ("Surge XT", "org.surge-synth-team.surge-xt");
const ATTACKY: &str = "patches_factory/Basses/Attacky.fxp";
const SURGE_FX: (&str, &str) = ("Surge XT Effects", "org.surge-synth-team.surge-xt-fx");
const CHAMBER: &str = "Airwindows/Ambience/Chamber.srgfx";

/// One offer for the stand-in to send after the next `Open`.
static OFFERS: Mutex<VecDeque<Selected>> = Mutex::new(VecDeque::new());
static STATES: Mutex<VecDeque<Vec<u8>>> = Mutex::new(VecDeque::new());
/// The browsers the app asked for, and the answers it gave.
static OPENED: Mutex<Vec<Open>> = Mutex::new(Vec::new());
static ANSWERS: Mutex<Vec<ToPlayer>> = Mutex::new(Vec::new());

fn launch(_: &Path, name: &str) -> std::io::Result<Option<Child>> {
    let name = name.to_owned();
    std::thread::spawn(move || stand_in(&name));
    Ok(None)
}

/// At each `Open`, offers the next selection, waits for its answer, then hides
/// the browser; stays until the app drops the link.
fn stand_in(name: &str) {
    let Ok((mut out, mut input)) = resident_ipc::connect(name) else {
        return;
    };
    while let Ok(Some(message)) = input.receive::<ToPlayer>() {
        let ToPlayer::Open(target) = message else {
            continue;
        };
        OPENED.lock().unwrap().push(target);
        let offer = OFFERS.lock().unwrap().pop_front();
        let bytes = STATES.lock().unwrap().pop_front();
        if let (Some(mut selected), Some(bytes)) = (offer, bytes) {
            let Ok(shared) = out.share(&bytes) else {
                return;
            };
            selected.target = target;
            selected.state = shared.reference.clone();
            if out.send(&ToEditor::Selected(selected)).is_err() {
                return;
            }
            match input.receive::<ToPlayer>() {
                Ok(Some(answer)) => ANSWERS.lock().unwrap().push(answer),
                _ => return,
            }
        }
        if out.send(&ToEditor::BrowserClosed { target }).is_err() {
            return;
        }
    }
}

fn key((name, id): (&str, &str), bundle_path: String) -> PluginKey {
    PluginKey {
        format: "CLAP".into(),
        id: id.into(),
        name: name.into(),
        vendor: String::new(),
        bundle_path,
    }
}

fn unused() -> resident_ipc::StateRef {
    resident_ipc::StateRef {
        name: String::new(),
        len: 0,
    }
}

fn patch(plugin: (&str, &str), patch: &str) -> Result<(), String> {
    let file = crate::e2e::patch_state_file(plugin.1, patch)?;
    offer(
        plugin,
        patch,
        std::fs::read(file).map_err(|e| e.to_string())?,
    );
    Ok(())
}

/// The stand-in offers the patch, as its state, when its browser is opened next.
pub(crate) fn offer(plugin: (&str, &str), patch: &str, state: Vec<u8>) {
    OFFERS.lock().unwrap().push_back(Selected {
        kit: None,
        reference: None,
        target: Open::Patch { track: 0 },
        plugin: key(plugin, String::new()),
        preset_name: Some(patch.into()),
        state: unused(),
    });
    STATES.lock().unwrap().push_back(state);
}

/// Later browsers are the stand-in's.
pub(crate) fn use_stand_in() {
    crate::patch_browse::start_with(|| Link::start(Path::new("stand-in"), launch));
}

/// The effect as the player sends it: with its reference to the preset file.
fn effect(plugin: (&str, &str), preset: &str) -> Result<(), String> {
    let reference = crate::patch_state::effect_reference("CLAP", plugin.1, preset, preset)?;
    let file = crate::patch_state::state_file(reference.clone())?;
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    OFFERS.lock().unwrap().push_back(Selected {
        kit: None,
        target: Open::Effect {
            track: 0,
            slot: None,
        },
        plugin: key(plugin, reference.plugin.bundle_path.clone()),
        preset_name: Some(preset.into()),
        reference: Some(Box::new(reference)),
        state: unused(),
    });
    STATES.lock().unwrap().push_back(bytes);
    Ok(())
}

/// Runs the cell `title` against one offer; checks that the stand-in got one
/// `Open` of `kind` and one accepting answer, and that the track then holds
/// `plugin` as `role` ('instrument' or 'effects'). Returns the written cell.
fn change(
    app: &mut Control,
    script: &Script,
    title: &str,
    kind: &str,
    (role, plugin): (&str, (&str, &str)),
) -> Result<Option<String>, String> {
    OPENED.lock().unwrap().clear();
    ANSWERS.lock().unwrap().clear();
    app.eval(script.cell(title)?, title)?;
    let opened = std::mem::take(&mut *OPENED.lock().unwrap());
    let answers = std::mem::take(&mut *ANSWERS.lock().unwrap());
    let wanted = matches!(
        (kind, opened.as_slice()),
        ("patch", [Open::Patch { .. }]) | ("effect", [Open::Effect { .. }])
    );
    if !wanted || answers != [ToPlayer::Applied(Ok(()))] {
        return Err(format!("{title}: opened {opened:?}, answered {answers:?}"));
    }
    let now: Value = serde_json::from_str(&app.eval(script.cell("track 0")?, "track 0")?)
        .map_err(|e| e.to_string())?;
    let held = match role {
        "instrument" => now["instrument"] == plugin.1,
        _ => now["effects"] == json!([plugin.1]),
    };
    if !held {
        return Err(format!(
            "{title}: track 0 holds {now}, not {} as {role}",
            plugin.0
        ));
    }
    Ok(crate::patch_browse::take_cell().map(|s| s.code))
}

pub fn run(app: &mut Control, script: &Script) -> Result<(), String> {
    use_stand_in();
    app.eval(script.cell("loop")?, "loop")?;

    patch(DEXED, LAVITAR)?;
    let cell = change(app, script, "change patch", "patch", ("instrument", DEXED))?;
    if !cell.is_some_and(|c| c.contains("patch.js').use(") && c.contains(LAVITAR)) {
        return Err("change patch wrote no cell for the patch".into());
    }
    patch(SURGE, ATTACKY)?;
    let cell = change(
        app,
        script,
        "easy changePatch",
        "patch",
        ("instrument", SURGE),
    )?;
    if cell.is_some() {
        return Err(format!("changePatch wrote a cell: {cell:?}"));
    }

    effect(SURGE_FX, CHAMBER)?;
    let cell = change(
        app,
        script,
        "change effect",
        "effect",
        ("effects", SURGE_FX),
    )?;
    let expected = script.cell("written effect cell")?;
    if cell.as_deref() != Some(expected) {
        return Err(format!("change effect wrote {cell:?}"));
    }
    app.eval(expected, "written effect cell")?;
    effect(SURGE_FX, CHAMBER)?;
    let cell = change(
        app,
        script,
        "easy changeEffect",
        "effect",
        ("effects", SURGE_FX),
    )?;
    if cell.is_some() {
        return Err(format!("changeEffect wrote a cell: {cell:?}"));
    }
    replace_signal_graph_node(app, script)?;
    app.log
        .event("signal_check", json!({"browserChange":true}))?;
    Ok(())
}

fn edge_keys(state: &Value, replace: Option<(i64, i64)>) -> Vec<String> {
    let mut edges: Vec<_> = state["graph"]["connections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| {
            let end = |end: &Value| {
                let id = end["instanceId"].as_f64().unwrap_or(-1.) as i64;
                let id = replace
                    .filter(|(old, _)| *old == id)
                    .map_or(id, |(_, new)| new);
                json!([end["type"], id, end["busIndex"]])
            };
            json!([edge["busType"], end(&edge["source"]), end(&edge["target"])]).to_string()
        })
        .collect();
    edges.sort();
    edges
}

fn replace_signal_graph_node(app: &mut Control, script: &Script) -> Result<(), String> {
    let read = |app: &mut Control, title: &str| -> Result<Value, String> {
        serde_json::from_str(&app.eval(script.cell(title)?, title)?)
            .map_err(|error| error.to_string())
    };
    let setup = read(app, "signal graph branch")?;
    check_signal_graph_bypass(app, &setup)?;
    let before = read(app, "signal graph state")?;
    let file = crate::e2e::patch_state_file(DEXED.1, LAVITAR)?;
    let mut arguments = json!({
        "instance": setup["left"], "trackId": setup["track"], "file": file,
        "patch": {"label":LAVITAR, "path":LAVITAR}, "replacement":key(DEXED, String::new()),
    });
    let apply = crate::gui::signal_graph::eval_preset;
    let rejection = match apply(app, &arguments) {
        Ok(_) => {
            return Err("Replacing an effect input with a synth audio output was accepted".into());
        }
        Err(error) => error,
    };
    let detail = crate::i18n::render(
        "signal_graph_replace_port",
        &[
            ("plugin", DEXED.0.into()),
            ("signal", "audio".into()),
            ("direction", "in".into()),
            ("bus", "0".into()),
        ],
    );
    if !rejection.starts_with(&detail)
        || rejection.contains(&crate::i18n::render(
            "signal_graph_replace_rollback",
            &[("error", String::new())],
        ))
    {
        return Err(format!(
            "Unexpected error for an incompatible replacement: {rejection}"
        ));
    }
    let rejected = read(app, "signal graph state")?;
    if edge_keys(&before, None) != edge_keys(&rejected, None)
        || before["nodes"] != rejected["nodes"]
    {
        return Err(format!(
            "Incompatible replacement changed the graph: {rejected}"
        ));
    }
    arguments["instance"] = setup["source"].clone();
    let next = apply(app, &arguments)?;
    let switched = read(app, "signal graph state")?;
    let old = setup["source"].as_f64().ok_or("Missing test instrument")? as i64;
    if edge_keys(&before, Some((old, next as i64))) != edge_keys(&switched, None)
        || switched["scope"].as_f64() != Some(next as f64)
        || !switched["nodes"].as_array().unwrap().iter().any(|node| {
            node["pluginId"] == DEXED.1 && node["instanceId"].as_f64() == Some(next as f64)
        })
    {
        return Err(format!(
            "Replacement did not keep the original branches: {switched}"
        ));
    }
    app.eval(script.cell("signal graph undo")?, "signal graph undo")?;
    let restored = read(app, "signal graph state")?;
    let restored_id = restored["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["pluginId"] == SURGE.1)
        .and_then(|node| node["instanceId"].as_f64())
        .ok_or("Undo did not restore the original instrument")? as i64;
    if edge_keys(&before, Some((old, restored_id))) != edge_keys(&restored, None) {
        return Err(format!(
            "Undo did not restore the original branches: {restored}"
        ));
    }
    Ok(())
}

fn check_signal_graph_bypass(app: &mut Control, setup: &Value) -> Result<(), String> {
    let read = |app: &mut Control| -> Result<repl_extension_api::signal_graph::Graph, String> {
        let mut snapshot = app.read_timeline_with_signal_graph(true)?;
        serde_json::from_value(snapshot["signalGraph"].take()).map_err(|error| error.to_string())
    };
    let left = setup["left"].as_f64().ok_or("Missing test effect")? as i32;
    let right = setup["right"].as_f64().ok_or("Missing sibling effect")? as i32;
    let loads = read(app)?.project_loads;
    for (project_loads, bypassed) in [(loads + 1, false), (loads, true), (loads, false)] {
        app.toggle_signal_graph_bypass(left, project_loads)?;
        let graph = read(app)?;
        let track = graph
            .tracks
            .iter()
            .find(|track| Some(track.id.as_str()) == setup["track"].as_str())
            .ok_or("Missing test track")?;
        for (instance, expected) in [(left, bypassed), (right, false)] {
            if !track
                .nodes
                .iter()
                .any(|node| node.instance_id == Some(instance) && node.bypassed == expected)
            {
                return Err(format!(
                    "Signal Flow effect {instance} should have bypass={expected}"
                ));
            }
        }
    }
    Ok(())
}
