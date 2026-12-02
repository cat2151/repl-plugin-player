use super::Control;
use crate::resources::Source;
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path, sync::OnceLock};

static TOGGLE_MIX: Source = Source::new(
    "src/signal-graph-mix.js",
    include_str!("../signal-graph-mix.js"),
);
static TOGGLE_BYPASS: Source = Source::new(
    "src/signal-graph-bypass.js",
    include_str!("../signal-graph-bypass.js"),
);
static SHOW_PLUGIN_UI: Source = Source::new(
    "src/signal-graph-show-ui.js",
    include_str!("../signal-graph-show-ui.js"),
);

impl Control {
    pub(crate) fn toggle_signal_graph_mix(
        &mut self,
        track_id: &str,
        project_loads: u64,
        field: &str,
    ) -> Result<(), String> {
        let args = json!({"trackId": track_id, "projectLoads": project_loads, "field": field});
        self.eval(
            &format!("({})({args})", TOGGLE_MIX.text()?),
            "Signal Flow track mix",
        )?;
        Ok(())
    }

    pub(crate) fn toggle_signal_graph_bypass(
        &mut self,
        instance: i32,
        project_loads: u64,
    ) -> Result<(), String> {
        let args = json!({"instanceId": instance, "projectLoads": project_loads});
        self.eval(
            &format!("({})({args})", TOGGLE_BYPASS.text()?),
            "Signal Flow effect bypass",
        )?;
        Ok(())
    }

    pub(crate) fn show_signal_graph_plugin_ui(
        &mut self,
        instance: i32,
        project_loads: u64,
    ) -> Result<(), String> {
        let args = json!({"instanceId": instance, "projectLoads": project_loads});
        self.eval(
            &format!("({})({args})", SHOW_PLUGIN_UI.text()?),
            "Signal Flow show plugin UI",
        )?;
        Ok(())
    }
}

pub(super) fn describe(graph: &mut Value, snapshot: &Value) {
    graph["project_loads"] = json!(snapshot["projectLoads"].as_f64().unwrap_or_default() as u64);
    if let Some(tracks) = graph["tracks"].as_array_mut() {
        for track in tracks {
            let clips = track["index"]
                .as_u64()
                .and_then(|index| snapshot["tracks"].get(index as usize))
                .and_then(|track| track["clips"].as_array())
                .into_iter()
                .flatten()
                .filter_map(clip)
                .collect();
            track["clips"] = Value::Array(clips);
            describe_plugins(track, &snapshot["signalPatches"]);
        }
    }
    if graph["master"].is_object() {
        describe_plugins(&mut graph["master"], &snapshot["signalPatches"]);
    }
}

fn clip(clip: &Value) -> Option<Value> {
    let kind = clip["clipType"].as_str()?;
    if !matches!(kind, "audio" | "midi") {
        return None;
    }
    let name = clip["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .or_else(|| Path::new(clip["filepath"].as_str()?).file_name()?.to_str())
        .map(str::to_owned)
        .or_else(|| clip["clipId"].as_str().map(str::to_owned))
        .unwrap_or_else(|| {
            clip["clipId"]
                .as_i64()
                .map_or(String::new(), |id| format!("#{id}"))
        });
    Some(json!({"kind":kind, "name":name, "muted":clip["muted"] == true}))
}

fn describe_plugins(track: &mut Value, patches: &Value) {
    for node in track["nodes"].as_array_mut().into_iter().flatten() {
        if let Some(instance) = node["instance_id"].as_i64() {
            if let Ok(instance) = i32::try_from(instance) {
                if let Some(effect) = plugin_is_effect(node, instance) {
                    node["effect"] = json!(effect);
                }
            }
            let patch = &patches[instance.to_string()];
            node["patch_name"] = patch["selection"]["label"]
                .as_str()
                .or_else(|| patch["label"].as_str())
                .map_or(Value::Null, |label| json!(label));
            if patch["details"].is_array() {
                node["patch_details"] = patch["details"].clone();
            }
            node["patch_path"] = patch["selection"]["path"].clone();
            node["patch_value"] = patch["selection"]["value"].clone();
        }
    }
}

fn plugin_is_effect(node: &Value, instance: i32) -> Option<bool> {
    if node["plugin_format"] != "CLAP" {
        return None;
    }
    // The resident browser also treats its curated CLAP effects as effects
    // before consulting the descriptor.
    static BUILTIN_EFFECTS: OnceLock<HashSet<String>> = OnceLock::new();
    let effects = BUILTIN_EFFECTS.get_or_init(|| {
        cmrt_core::builtin_effect_plugins()
            .into_iter()
            .map(|plugin| plugin.plugin_id)
            .collect()
    });
    if effects.contains(node["plugin_id"].as_str()?) {
        return Some(true);
    }
    crate::patch_state::clap::is_effect(instance)
}
