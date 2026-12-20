//! Expire application-owned diagnostic logs and temporary MIDI imports after startup.
use regex::Regex;
use std::{
    ffi::{OsStr, OsString},
    fs,
    os::windows::fs::MetadataExt,
    path::Path,
    time::{Duration, SystemTime},
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

pub const MIDI_DIRECTORY: &str = "generated-midi";
const RETENTION: Duration = Duration::from_secs(24 * 60 * 60);

pub fn start(active_session: Option<OsString>) {
    let _ = std::thread::Builder::new()
        .name("file retention".into())
        .spawn(move || {
            if let Ok(root) = crate::resources::user_directory() {
                expire(&root, active_session.as_deref(), SystemTime::now());
            }
        });
}

fn expire(root: &Path, active_session: Option<&OsStr>, now: SystemTime) {
    // A junction or symlink can redirect these paths outside the app directory.
    if !plain_directory(root) {
        return;
    }
    let Some(cutoff) = now.checked_sub(RETENTION) else {
        return;
    };
    let logs = Regex::new(
        r"^([0-9]{4}-[0-9]{2}-[0-9]{2}_[0-9]{2}-[0-9]{2}-[0-9]{2}_[0-9]+)\.(?:jsonl|frames\.jsonl|native\.(?:stdout|stderr)\.log)$",
    )
    .expect("session log filename pattern");
    let midi = Regex::new(r"^[0-9]+-[0-9]+-[0-9]+(?:-outside-song)?\.mid$")
        .expect("generated MIDI filename pattern");
    expire_files(&root.join(crate::log::DIRECTORY), cutoff, |name| {
        logs.captures(name)
            .is_some_and(|parts| active_session != Some(OsStr::new(&parts[1])))
    });
    expire_files(&root.join(MIDI_DIRECTORY), cutoff, |name| {
        midi.is_match(name)
    });
}

fn plain_directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| {
        meta.is_dir() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    })
}

fn expire_files(directory: &Path, cutoff: SystemTime, owned: impl Fn(&str) -> bool) {
    if !plain_directory(directory) {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(&owned)
            && entry.metadata().is_ok_and(|meta| {
                meta.is_file()
                    && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                    && meta.modified().is_ok_and(|modified| modified < cutoff)
            })
        {
            // A busy or inaccessible file can be retried at the next startup.
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests;
