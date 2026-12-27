//! Read the same cache and exclusive Role / Kind classifier as cat-plugin-player.
//!
//! `list` runs synchronously on the UI/control thread, so the catalog is read and classified once
//! and held for the whole process.
use cmrt_patches::{
    PatchRole, PatchRoleIndex, PatchRoleInput,
    monophonic::{MONOPHONIC, MonophonicCandidate, monophonic_chord_indices},
};
use cmrt_tui_core::patch_catalog_cache;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, mpsc},
};

type Groups = BTreeMap<(String, String), Vec<CatalogPatch>>;

struct CatalogPatch {
    display: String,
    category: Option<String>,
    /// Known to play one note at a time; `false` when nobody has judged it.
    mono: bool,
    drum_kit: bool,
    notes: Vec<(u8, Option<String>)>,
}

struct Entry {
    id: String,
    plugin: String,
    patch: String,
    role: Option<PatchRole>,
    kind: Option<&'static str>,
    drum_kit: bool,
    /// Every note a drum kit plays, with its sound's name.
    notes: Vec<(u8, Option<String>)>,
}

type Held = Mutex<Option<Arc<Vec<Entry>>>>;

static HELD: Held = Mutex::new(None);

struct Sources {
    cache: Option<PathBuf>,
    fallback: PathBuf,
    presets: PathBuf,
}

impl Sources {
    fn current() -> Result<Self, String> {
        let player = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or("LOCALAPPDATA is unavailable")?
            .join("cat-plugin-player");
        Ok(Self {
            cache: patch_catalog_cache::cache_file_path(),
            fallback: player.join("patch-catalog/surge-xt.json"),
            presets: player.join("patch-filter-presets.json"),
        })
    }

    fn read(&self) -> Result<Vec<Entry>, String> {
        let loaded = match self.cache.as_deref().filter(|p| p.exists()) {
            Some(_) => patch_catalog_cache::load(),
            None => patch_catalog_cache::load_from(&self.fallback),
        }
        .map_err(|e| format!("{e:#}"))?;
        let users: Vec<(String, String)> = match std::fs::read(&self.presets) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e.to_string()),
        };
        let (snapshot, _) = loaded.into_parts();
        let mut groups = Groups::new();
        for (index, patch) in snapshot.audio_patches().iter().enumerate() {
            let plugin = snapshot
                .patch_plugins()
                .audio_info_for_ref(&patch.reference)
                .map_err(|e| e.to_string())?;
            let Some(id) = plugin.plugin_id.as_deref() else {
                continue;
            };
            if !cmrt_patches::supports_catalog_clap_plugin(id)
                || !Path::new(&plugin.plugin_path)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("clap"))
            {
                continue;
            }
            let display = &patch.reference.display;
            let kit = (snapshot.load_measurements().get(display)).filter(|m| m.drum_kit);
            // The catalog marks mono patches without `users`; `classify` marks them again.
            let unmarked = snapshot.known_mono().get(&index);
            groups
                .entry((id.to_owned(), plugin.name.clone()))
                .or_default()
                .push(CatalogPatch {
                    display: display.clone(),
                    category: unmarked.unwrap_or(&patch.selector_category).clone(),
                    mono: unmarked.is_some(),
                    drum_kit: kit.is_some(),
                    notes: kit.map_or_else(Vec::new, |m| {
                        let notes = m.drum_kit_notes.as_deref().unwrap_or_default();
                        named(notes, &m.drum_kit_note_names)
                    }),
                });
        }
        Ok(classify(groups, &users))
    }
}

pub fn list(role: &str, kind: &str) -> Result<Value, String> {
    let role = PatchRole::ALL
        .into_iter()
        .find(|r| r.key() == role)
        .ok_or_else(|| format!("Unknown catalog role: {role}"))?;
    let entries = held(&HELD, read_current)?;
    Ok(filter(&entries, role, kind))
}

/// Pitched patch candidates by plugin, from the same held catalog as `list`.
/// Those of the plugin named `plugin` only, when given.
pub fn instruments(plugin: Option<&str>) -> Result<Value, String> {
    let entries = held(&HELD, read_current)?;
    let mut plugins = BTreeMap::<_, (&str, Vec<&str>)>::new();
    for entry in entries
        .iter()
        .filter(|e| !e.drum_kit && e.role != Some(PatchRole::Drum))
        .filter(|e| plugin.is_none_or(|name| e.plugin == name))
    {
        plugins
            .entry(&entry.id)
            .or_insert_with(|| (&entry.plugin, Vec::new()))
            .1
            .push(&entry.patch);
    }
    Ok(plugins
        .into_iter()
        .map(|(id, (plugin, patches))| json!({"format":"CLAP", "pluginId":id, "plugin":plugin, "patches":patches}))
        .collect())
}

/// Each of `notes` with its name from `names`. The catalog ends a name with ` +N` for the
/// N other samples on the note, which says nothing about its sound.
fn named(notes: &[u8], names: &[(u8, String)]) -> Vec<(u8, Option<String>)> {
    let sound = |name: &str| match name.rsplit_once(" +") {
        Some((sound, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
            sound.to_owned()
        }
        _ => name.to_owned(),
    };
    let name = |note| names.iter().find(|(named, _)| *named == note);
    (notes.iter())
        .map(|&note| (note, name(note).map(|(_, name)| sound(name))))
        .collect()
}

/// Drum kit patches (several drums on one patch), in catalog order.
pub fn drum_kits() -> Result<Value, String> {
    let entries = held(&HELD, read_current)?;
    Ok(entries
        .iter()
        .filter(|e| e.drum_kit)
        .map(|e| {
            json!({"format":"CLAP", "pluginId":e.id, "plugin":e.plugin, "patch":e.patch,
                "notes":e.notes})
        })
        .collect())
}

/// The catalog is not being read, so `list` and the others answer without waiting for a read
/// on another thread (they still read it themselves when nothing is held).
pub fn idle() -> bool {
    !matches!(HELD.try_lock(), Err(std::sync::TryLockError::WouldBlock))
}

fn read_current() -> Result<Vec<Entry>, String> {
    prepare_from_portable();
    Sources::current()?.read()
}

/// Builds cmrt's cache from its portable/ files when absent (fetched from cat-music-patterns if
/// needed), so the Surge XT catalog is only the fallback.
fn prepare_from_portable() {
    use cmrt_catalog_portable as portable;
    match portable::prepare_with_cmrt_config() {
        Ok(portable::Prepared::Existing) => {}
        Ok(portable::Prepared::Converted(summary)) => {
            eprintln!("{}", summary.log_line());
            for error in &summary.conversion.version_errors {
                eprintln!("Patch catalog from portable/: version unavailable: {error}");
            }
        }
        Err(error) => eprintln!("Patch catalog from portable/ failed: {error:#}"),
    }
}

/// Builds the held catalog on another thread. A `list` that arrives meanwhile waits on the same
/// lock instead of reading again; a failure is left for `list` to report.
pub fn preload() {
    std::thread::spawn(|| {
        let _ = held(&HELD, read_current);
    });
}

/// Drops the held catalog and reads it again on another thread. Returns once that thread holds
/// the lock, so the next `list` waits for the new catalog instead of reading it itself; a failure
/// is left for `list` to report.
pub fn reload() {
    let (locked, wait) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = rebuild(
            &HELD,
            || {
                let _ = locked.send(());
            },
            read_current,
        );
    });
    let _ = wait.recv();
}

/// A failed read leaves the slot empty so the next call reads again.
fn held(
    slot: &Held,
    read: impl FnOnce() -> Result<Vec<Entry>, String>,
) -> Result<Arc<Vec<Entry>>, String> {
    crate::patch_timing::part("catalog", || {
        let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entries) = slot.as_ref() {
            return Ok(entries.clone());
        }
        fill(&mut slot, read)
    })
}

/// Empties the slot and reads into it, calling `locked` once the lock is held.
fn rebuild(
    slot: &Held,
    locked: impl FnOnce(),
    read: impl FnOnce() -> Result<Vec<Entry>, String>,
) -> Result<Arc<Vec<Entry>>, String> {
    let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
    *slot = None;
    locked();
    fill(&mut slot, read)
}

fn fill(
    slot: &mut Option<Arc<Vec<Entry>>>,
    read: impl FnOnce() -> Result<Vec<Entry>, String>,
) -> Result<Arc<Vec<Entry>>, String> {
    let entries = Arc::new(read()?);
    *slot = Some(entries.clone());
    Ok(entries)
}

/// Marks the chord patches known to be mono, which the classifier then puts in lead. All plugins
/// go in one call, because it compiles every rule's pattern.
fn mark_monophonic(groups: &mut Groups, users: &[(String, String)]) {
    let moved = {
        let mono: Vec<_> = groups
            .iter()
            .flat_map(|((_, plugin), patches)| patches.iter().map(move |patch| (plugin, patch)))
            .filter(|(_, patch)| patch.mono)
            .map(|(plugin, patch)| (plugin, patch, patch.display.to_lowercase()))
            .collect();
        let candidates: Vec<_> = mono
            .iter()
            .map(|(plugin, patch, normalized)| MonophonicCandidate {
                mono: true,
                role: PatchRoleInput {
                    display: &patch.display,
                    normalized_display: normalized,
                    selector_category: patch.category.as_deref(),
                    plugin: Some(plugin),
                },
            })
            .collect();
        monophonic_chord_indices(&candidates, users)
    };
    let mono = groups.values_mut().flatten().filter(|patch| patch.mono);
    for (index, patch) in mono.enumerate() {
        if moved.binary_search(&index).is_ok() {
            patch.category = Some(MONOPHONIC.into());
        }
    }
}

/// Roles are exclusive within one plugin, so each plugin's patches are classified together.
fn classify(mut groups: Groups, users: &[(String, String)]) -> Vec<Entry> {
    mark_monophonic(&mut groups, users);
    let mut entries = Vec::new();
    for ((id, name), patches) in groups {
        let normalized: Vec<_> = patches
            .iter()
            .map(|patch| patch.display.to_lowercase())
            .collect();
        let index = PatchRoleIndex::build(
            patches
                .iter()
                .zip(&normalized)
                .map(|(patch, n)| PatchRoleInput {
                    display: &patch.display,
                    normalized_display: n,
                    selector_category: patch.category.as_deref(),
                    plugin: Some(&name),
                }),
            users,
        );
        for CatalogPatch {
            display,
            drum_kit,
            notes,
            ..
        } in patches
        {
            entries.push(Entry {
                role: index.role_of(&display),
                kind: index.preset_label_of(&display),
                id: id.clone(),
                plugin: name.clone(),
                patch: display,
                drum_kit,
                notes,
            });
        }
    }
    entries
}

fn filter(entries: &[Entry], role: PatchRole, kind: &str) -> Value {
    entries
        .iter()
        .filter(|e| e.role == Some(role) && e.kind == Some(kind))
        .map(|e| json!({"format":"CLAP", "pluginId":e.id, "plugin":e.plugin, "patch":e.patch}))
        .collect()
}

#[cfg(test)]
mod tests;
