//! The table of prepared Surge XT Effects states: the one cat-plugin-player
//! saved, or else one fetched into this app's own cache.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

const URL: &str =
    "https://raw.githubusercontent.com/cat2151/cat-music-patterns/main/surge-xt-fx-states.json";
const FILE: &str = "surge-xt-fx-states.json";
const FORMAT_VERSION: u32 = 1;

#[derive(Debug, PartialEq)]
pub(super) struct Table {
    /// Keyed by the lowercase hex SHA-256 of the `.srgfx` file.
    states: HashMap<String, Vec<u8>>,
}

#[derive(Deserialize)]
struct File {
    format_version: u32,
    plugin_id: String,
    states: HashMap<String, Entry>,
}

#[derive(Deserialize)]
struct Entry {
    /// Hex of the state.
    state: String,
}

impl Table {
    pub(super) fn parse(bytes: &[u8]) -> Result<Self, String> {
        let file: File = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if file.format_version != FORMAT_VERSION || file.plugin_id != super::PLUGIN_ID {
            return Err(format!(
                "unsupported table: format_version {}, plugin_id {}",
                file.format_version, file.plugin_id
            ));
        }
        let states = file.states.into_iter().map(|(hash, entry)| {
            crate::control::decode_hex(&entry.state)
                .map(|state| (hash.clone(), state))
                .map_err(|e| format!("{hash}: {e}"))
        });
        Ok(Self {
            states: states.collect::<Result<_, _>>()?,
        })
    }

    /// The state prepared for the content `preset` of a preset file.
    pub(super) fn state(&self, preset: &[u8]) -> Option<&[u8]> {
        self.states.get(&key(preset)).map(Vec::as_slice)
    }
}

pub(super) fn key(preset: &[u8]) -> String {
    let digest = Sha256::digest(preset);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Waits for the network when cat-plugin-player has not saved a table.
pub(super) fn load() -> Result<Table, String> {
    let own = crate::resources::user_directory()?.join("cache").join(FILE);
    load_from(&players()?, &own, fetch)
}

fn players() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA")
        .map(|root| {
            PathBuf::from(root)
                .join("cat-plugin-player/patch-catalog")
                .join(FILE)
        })
        .ok_or_else(|| "LOCALAPPDATA is unavailable".into())
}

/// The table at `player`, which is only read; else what `fetch` gets, kept at
/// `own`; else the one kept there before.
pub(super) fn load_from(
    player: &Path,
    own: &Path,
    fetch: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<Table, String> {
    let saved = |path: &Path| {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        Table::parse(&bytes)
    };
    if let Ok(table) = saved(player) {
        return Ok(table);
    }
    let fetched = fetch().and_then(|bytes| Table::parse(&bytes).map(|table| (table, bytes)));
    match fetched {
        Ok((table, bytes)) => {
            if let Err(error) = crate::resources::write_replacing(own, &bytes) {
                eprintln!("Surge XT Effects states: {error}");
            }
            Ok(table)
        }
        Err(error) => saved(own).map_err(|_| error),
    }
}

fn fetch() -> Result<Vec<u8>, String> {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .new_agent()
        .get(URL)
        .call()
        .and_then(|mut response| response.body_mut().read_to_vec())
        .map_err(|e| format!("{URL}: {e}"))
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
