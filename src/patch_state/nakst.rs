//! Apricot and Altitude patches, loaded into the running instance through the CLAP
//! preset-load extension instead of a state file.
use super::clap::Plugin;
use std::path::Path;

/// Fails as [`load`] would on a patch that cannot be found, without an instance.
pub(super) fn check(path: &Path) -> Result<(), String> {
    cmrt_core::nakst::check_synthpatch(path).map_err(|e| format!("{e:#}"))
}

/// The patch is in the instance when this returns.
pub(super) fn load(plugin: Plugin, path: &Path) -> Result<(), String> {
    // SAFETY: `Plugin` is a live instance, used on the control (CLAP main) thread.
    unsafe { cmrt_core::nakst::load_synthpatch(plugin.raw().cast(), path) }
        .map_err(|e| format!("{e:#}"))
}
