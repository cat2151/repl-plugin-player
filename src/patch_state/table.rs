//! Where each plugin keeps its patches, resolved from cmrt's config and its built-in effects.
//!
//! The patch catalog is not read: the first patch cell would wait for it, while the config
//! alone resolves the same folders in a few milliseconds.
use crate::i18n::render;
use std::sync::{Mutex, PoisonError};

pub(super) struct Table {
    pub(super) plugins: Vec<Plugin>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Plugin {
    pub(super) format: String,
    pub(super) id: String,
    pub(super) bundle_path: String,
    pub(super) roots: Vec<String>,
}

/// Kept for the process; made again only when a lookup misses.
static TABLE: Mutex<Option<Table>> = Mutex::new(None);

impl Table {
    pub(super) fn plugin(&self, format: &str, id: &str) -> Result<&Plugin, String> {
        self.plugins
            .iter()
            .find(|p| p.format == format && p.id == id)
            .ok_or_else(|| render("patch_state_02", &[("plugin", id.into())]))
    }
}

/// Makes the table on another thread; a failure is left for the first lookup to report.
pub fn preload() {
    std::thread::spawn(|| {
        let mut slot = TABLE.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_none() {
            *slot = read().ok();
        }
    });
}

/// What `find` finds in the kept table, or else in one made again.
pub(super) fn lookup<T>(find: impl Fn(&Table) -> Result<T, String>) -> Result<T, String> {
    crate::patch_timing::part("roots", || {
        let mut slot = TABLE.lock().unwrap_or_else(PoisonError::into_inner);
        lookup_in(&mut slot, read, find)
    })
}

pub(super) fn lookup_in<T>(
    slot: &mut Option<Table>,
    read: impl FnOnce() -> Result<Table, String>,
    find: impl Fn(&Table) -> Result<T, String>,
) -> Result<T, String> {
    if let Some(Ok(found)) = slot.as_ref().map(&find) {
        return Ok(found);
    }
    find(slot.insert(read()?))
}

pub(super) fn read() -> Result<Table, String> {
    use cmrt_runtime::{Config, PatchBase};
    let config = Config::load_or_default().map_err(|e| format!("{e:#}"))?;
    let (instruments, _) = cmrt_runtime::catalog_plugin_roots(&config);
    let instruments = instruments.into_iter().filter_map(|plugin| {
        let roots = match plugin.base {
            PatchBase::Shared(base) => vec![base],
            PatchBase::PerRoot(roots) => roots.into_iter().map(|root| root.dir).collect(),
            PatchBase::None => plugin.dirs,
        };
        Some(clap(plugin.plugin_id?, plugin.plugin_path, roots))
    });
    let effects = cmrt_core::builtin_effect_plugins()
        .into_iter()
        .map(|effect| {
            let root = effect.preset_root.to_string_lossy().into_owned();
            clap(effect.plugin_id, effect.plugin_path, vec![root])
        });
    Ok(Table {
        plugins: instruments.chain(effects).collect(),
    })
}

fn clap(id: String, bundle_path: String, roots: Vec<String>) -> Plugin {
    Plugin {
        format: "CLAP".into(),
        id,
        bundle_path,
        roots: roots.iter().map(|root| simplified(root)).collect(),
    }
}

/// `\\?\C:\x` as `C:\x`, so a path found under a root matches the one a browser offers.
fn simplified(path: &str) -> String {
    match path.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.into(),
        _ => path.into(),
    }
}
