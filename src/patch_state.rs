//! A state file that restores one of the catalog's patches, found from the
//! patch's display path in the table of patch folders ([`table`]), and the
//! same patch put into a live instance of its plugin ([`into`]).
use crate::{
    host::PluginKey,
    i18n::render,
    patch_reference::{PatchReference, Source},
};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

mod built;
pub mod clap;
mod dexed;
mod floe;
pub(crate) mod held;
mod into;
mod jc303;
mod nakst;
mod roots;
mod samples;
pub(crate) mod sforzando;
pub(crate) mod surge_fx;
mod table;

#[cfg(test)]
use roots::locate;
use roots::reference;

pub use into::{StateOut, patch_into};
pub use table::preload;

/// The reference to the catalog patch `patch` (its display path).
pub fn patch_reference(
    format: &str,
    plugin_id: &str,
    patch: &str,
) -> Result<PatchReference, String> {
    table::lookup(|table| reference(table, format, plugin_id, patch))
}

/// A state file for `reference`, made without an instance to put it into. Runs
/// on the control thread, where a missing template is taken from a new
/// instance; fails on a patch that takes the live instance.
pub fn state_file(reference: PatchReference) -> Result<PathBuf, String> {
    let names = [
        ("patch", reference.display.clone()),
        ("plugin", reference.plugin.id.clone()),
    ];
    let needed = || render("patch_state_07", &names);
    let state = into::into(|| Err(needed()), into::prepare(reference)?, false)?;
    write(&state_name(), &state.ok_or_else(needed)?)
}

/// Fails on a patch [`into_instance`] could not read, before an instance exists.
pub fn check(reference: &PatchReference) -> Result<(), String> {
    into::check(reference)
}

/// The patch put into the track instance `instance`: `None` when it went in
/// directly (finishing after this returns), else a state file the caller loads
/// into the instance. `fresh` tells the instance is new.
pub fn into_instance(
    reference: PatchReference,
    instance: i32,
    fresh: bool,
) -> Result<Option<PathBuf>, String> {
    read_samples(&reference, &AtomicBool::new(false));
    let prepared = into::prepare(reference)?;
    let state = into::into(|| clap::Plugin::of(instance), prepared, fresh)?;
    state.map(|state| write(&state_name(), &state)).transpose()
}

/// Whether the state for `reference` is built on a template.
fn templated(reference: &PatchReference) -> bool {
    reference.plugin.format == "CLAP" && built::builds(&reference.plugin.id, &reference.source)
}

/// Takes the samples of the catalog patch out of the file cache of Windows, as they are when
/// the patch was not used for long.
pub(crate) fn uncache_samples(format: &str, plugin_id: &str, patch: &str) -> Result<(), String> {
    let reference = patch_reference(format, plugin_id, patch)?;
    if templated(&reference) {
        samples::uncache(&built::samples(&reference.source));
    }
    Ok(())
}

fn read_samples(reference: &PatchReference, cancelled: &AtomicBool) {
    if templated(reference) {
        samples::read_ahead(&built::samples(&reference.source), cancelled);
    }
}

/// A file holding the catalog patch `patch` prepared for an evolve host,
/// which hands it to [`patch_into`] once the instance exists. Returns once the
/// samples the plugin will open are read too, or `cancelled`. Runs on any thread.
pub fn prepared_file(
    format: &str,
    plugin_id: &str,
    patch: &str,
    cancelled: &AtomicBool,
) -> Result<PathBuf, String> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let prepared = into::prepare(patch_reference(format, plugin_id, patch)?)?;
    read_samples(&prepared.reference, cancelled);
    let name = format!(
        "patch-job-{}-{}.bin",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    write(&name, &prepared.to_bytes()?)
}

/// The effect preset file `path` as a cell names it: relative to the one root
/// of the plugin holding it, its parts joined by `/`. A plugin whose presets
/// are built in names its root itself, which is empty.
pub fn effect_preset(format: &str, plugin_id: &str, path: &Path) -> Result<String, String> {
    let plugin = table::lookup(|table| table.plugin(format, plugin_id).cloned())?;
    let named: Vec<String> = plugin
        .roots
        .iter()
        .filter_map(|root| path.strip_prefix(root).ok())
        .map(|relative| {
            let parts: Vec<_> = relative.iter().map(|p| p.to_string_lossy()).collect();
            parts.join("/")
        })
        .collect();
    let display = path.display().to_string();
    match named.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(render(
            "patch_state_00",
            &[("patch", display), ("plugin", plugin_id.into())],
        )),
        _ => Err(render(
            "patch_state_01",
            &[("patch", display), ("plugin", plugin_id.into())],
        )),
    }
}

/// The reference to the effect preset `preset` (as [`effect_preset`] names it)
/// with the player's selector `value` inside the file, which is under the one
/// root holding it.
pub fn effect_reference(
    format: &str,
    plugin_id: &str,
    preset: &str,
    value: &str,
) -> Result<PatchReference, String> {
    let plugin = table::lookup(|table| table.plugin(format, plugin_id).cloned())?;
    let missing = |key| {
        render(
            key,
            &[("patch", preset.into()), ("plugin", plugin_id.into())],
        )
    };
    let parts: Vec<&str> = preset.split('/').filter(|_| !preset.is_empty()).collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains(['\\', ':']))
    {
        return Err(missing("patch_state_00"));
    }
    let found: Vec<PathBuf> = plugin
        .roots
        .iter()
        .map(|root| parts.iter().fold(PathBuf::from(root), |p, s| p.join(s)))
        .filter(|path| path.is_file())
        .collect();
    let path = match found.as_slice() {
        [one] => one.clone(),
        [] => return Err(missing("patch_state_00")),
        _ => return Err(missing("patch_state_01")),
    };
    Ok(PatchReference {
        plugin: PluginKey {
            format: format.into(),
            id: plugin_id.into(),
            name: String::new(),
            vendor: String::new(),
            bundle_path: plugin.bundle_path,
        },
        source: Source::Effect {
            path,
            value: value.into(),
        },
        display: preset.into(),
    })
}

/// This process's state file.
fn state_name() -> String {
    format!("patch-state-{}.bin", std::process::id())
}

fn write(name: &str, state: &[u8]) -> Result<PathBuf, String> {
    let path = std::env::temp_dir().join("repl-plugin-player").join(name);
    std::fs::create_dir_all(path.parent().expect("joined")).map_err(|e| e.to_string())?;
    std::fs::write(&path, state).map_err(|e| e.to_string())?;
    Ok(path)
}

/// The state for a `reference` that needs no template: a Surge XT Effects state
/// prepared ahead, or its patch file converted.
fn state(reference: &PatchReference) -> Result<Vec<u8>, String> {
    if let Some(preset) = surge_fx::preset(reference) {
        return surge_fx::state(preset);
    }
    let bundle = Path::new(&reference.plugin.bundle_path);
    cmrt_patches::prepare_catalog_clap_patch_state(
        &reference.plugin.id,
        bundle,
        converted(reference)?,
    )
    .map_err(|e| e.to_string())
}

/// The patch file of `reference` that is converted to its state; fails when
/// there is no conversion, as for a plugin that is not CLAP.
fn converted(reference: &PatchReference) -> Result<&Path, String> {
    let id = &reference.plugin.id;
    match &reference.source {
        Source::Catalog { path, .. }
            if reference.plugin.format == "CLAP"
                && cmrt_patches::supports_catalog_clap_plugin(id) =>
        {
            Ok(path)
        }
        _ => Err(render("patch_state_02", &[("plugin", id.clone())])),
    }
}

#[cfg(test)]
#[path = "patch_state_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "patch_state_into_tests.rs"]
mod into_tests;

#[cfg(test)]
#[path = "patch_state_live_tests.rs"]
mod live_tests;

#[cfg(test)]
#[path = "patch_state_table_tests.rs"]
mod table_tests;
