//! JC303 presets, built on the plugin's template. A preset names its choices, and
//! only a live instance tells their numbers, so no state is made ahead.
use super::clap::Plugin;
use cmrt_core::jc303_preset::{choice_index, jc303_state_blob};
use std::path::Path;

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Fails on a preset that is not a JSON object, without an instance.
pub(super) fn check(path: &Path) -> Result<(), String> {
    serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&read(path)?)
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub(super) fn state(plugin: Plugin, template: &[u8], path: &Path) -> Result<Vec<u8>, String> {
    jc303_state_blob(template, &read(path)?, |id, name| {
        choice_index(id, name, |param, value| {
            Ok(plugin
                .value_text(param, value)
                .map_err(std::io::Error::other)?)
        })
    })
    .map_err(|e| format!("{}: {e:#}", path.display()))
}
