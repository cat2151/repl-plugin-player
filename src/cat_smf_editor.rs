//! What this app reads from cat-smf-editor's files, so that both apps share one setting.
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// `name` in cat-smf-editor's directory; `None` without `LOCALAPPDATA`.
pub(crate) fn file(name: &str) -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|path| !path.is_empty())
        .map(|root| PathBuf::from(root).join("cat-smf-editor").join(name))
}

#[derive(Deserialize)]
struct Settings {
    #[serde(default = "default_port")]
    voicevox_port: u16,
}

fn default_port() -> u16 {
    voicevox_voices::DEFAULT_PORT
}

/// The VOICEVOX engine's port, `voicevox_port` in cat-smf-editor's `settings.toml`.
pub(crate) fn voicevox_port() -> Result<u16, String> {
    file("settings.toml").map_or(Ok(default_port()), |path| port_in(&path))
}

fn port_in(path: &Path) -> Result<u16, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(default_port()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    toml::from_str::<Settings>(&text)
        .map(|settings| settings.voicevox_port)
        .map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests;
