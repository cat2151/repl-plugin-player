//! Surge XT Effects states prepared ahead: the state for a `.srgfx` preset,
//! keyed by the content of the file ([`table`]).
use crate::{
    i18n::render,
    patch_reference::{PatchReference, Source},
};
use std::{collections::HashMap, path::Path, sync::OnceLock};
use table::Table;

mod table;

pub(crate) const PLUGIN_ID: &str = "org.surge-synth-team.surge-xt-fx";

/// Loaded once for the process, at startup on another thread.
static TABLE: OnceLock<Result<Table, String>> = OnceLock::new();
static NAMES: OnceLock<HashMap<Vec<u8>, Option<String>>> = OnceLock::new();

/// The preset file of `reference` when its state is one prepared here.
pub(super) fn preset(reference: &PatchReference) -> Option<&Path> {
    match &reference.source {
        Source::Effect { path, .. }
            if reference.plugin.format == "CLAP" && reference.plugin.id == PLUGIN_ID =>
        {
            Some(path)
        }
        _ => None,
    }
}

/// The prepared state for the preset file `path`.
pub(super) fn state(path: &Path) -> Result<Vec<u8>, String> {
    state_in(path, || TABLE.get_or_init(table::load))
}

fn state_in<'a>(
    path: &Path,
    table: impl FnOnce() -> &'a Result<Table, String>,
) -> Result<Vec<u8>, String> {
    let preset = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let table = table()
        .as_ref()
        .map_err(|e| render("patch_state_06", &[("error", e.clone())]))?;
    table.state(&preset).map(<[u8]>::to_vec).ok_or_else(|| {
        let patch = path.display().to_string();
        render("patch_state_05", &[("patch", patch)])
    })
}

pub(crate) fn preload_names() {
    NAMES.get_or_init(names);
}

pub(crate) fn name_for_state(state: &[u8]) -> Option<&'static str> {
    NAMES.get_or_init(names).get(state)?.as_deref()
}

fn names() -> HashMap<Vec<u8>, Option<String>> {
    let mut names = HashMap::new();
    let Some(root) = cmrt_server_config::default_surge_fx_preset_root() else {
        return names;
    };
    let Ok(table) = TABLE.get_or_init(table::load) else {
        return names;
    };
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "srgfx") {
                let Ok(file) = std::fs::read(&path) else {
                    continue;
                };
                let Some(state) = table.state(&file) else {
                    continue;
                };
                let Ok(relative) = path.strip_prefix(&root) else {
                    continue;
                };
                let name = relative
                    .with_extension("")
                    .to_string_lossy()
                    .replace('\\', " / ");
                names
                    .entry(state.to_vec())
                    .and_modify(|entry| *entry = None)
                    .or_insert(Some(name));
            }
        }
    }
    names
}
