//! The effect presets cat-plugin-player's effect browser lists (`cmrt_core::AudioEffectCatalog`),
//! each named as an effect cell names it, so a script can pass one to `effect.use` as it is.
//!
//! Scanning the preset folders is slow, so the list is made once on another thread at startup
//! and held for the whole process.
use cmrt_core::AudioEffectCatalog;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, PoisonError};

static HELD: Mutex<Option<Arc<Value>>> = Mutex::new(None);

/// `[{format, pluginId, plugin, preset, value, name, category, kind}]` in catalog order.
pub fn list() -> Result<Value, String> {
    let mut slot = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(list) = slot.as_ref() {
        return Ok((**list).clone());
    }
    let list = Arc::new(read()?);
    *slot = Some(list.clone());
    Ok((*list).clone())
}

/// The list is not being read, so `list` answers without waiting for a read on another thread.
pub fn idle() -> bool {
    !matches!(HELD.try_lock(), Err(std::sync::TryLockError::WouldBlock))
}

/// Builds the held list on another thread. A `list` that arrives meanwhile waits on the same
/// lock; a failure is left for `list` to report.
pub fn preload() {
    std::thread::spawn(|| {
        let _ = list();
    });
}

fn read() -> Result<Value, String> {
    let catalog = AudioEffectCatalog::discover();
    let mut entries = Vec::new();
    let mut unnamed = Vec::new();
    for preset in catalog.presets() {
        let plugin = catalog.plugin(&preset.plugin).map_err(|e| e.to_string())?;
        // A preset outside its plugin's preset folder could not be restored by `effect.use`, so
        // it is left out.
        let named = crate::patch_state::effect_preset("CLAP", &plugin.plugin_id, &preset.path);
        match named {
            Err(error) => unnamed.push(format!("{}: {error}", preset.display)),
            Ok(path) => entries.push(json!({
                "format": "CLAP",
                "pluginId": plugin.plugin_id,
                "plugin": plugin.name,
                "preset": path,
                "value": preset.value,
                "name": preset.name,
                "category": preset.category,
                "kind": preset.kind,
            })),
        }
    }
    if let Some(first) = unnamed.first() {
        if entries.is_empty() {
            return Err(first.clone());
        }
        eprintln!(
            "Effect catalog: {} presets left out, the first {first}",
            unnamed.len()
        );
    }
    Ok(Value::Array(entries))
}
