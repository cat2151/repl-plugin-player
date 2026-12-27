use super::{Layout, file};
use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(super) struct Entry {
    pub timestamp: String,
    pub path: PathBuf,
    pub snapshot: Result<Snapshot, String>,
}

pub(super) struct Snapshot {
    pub name: Option<String>,
    pub pinned: bool,
    pub layout: toml::Table,
}

impl Entry {
    pub fn name(&self) -> Option<&str> {
        self.snapshot.as_ref().ok()?.name.as_deref()
    }

    pub fn pinned(&self) -> bool {
        self.snapshot.as_ref().is_ok_and(|snapshot| snapshot.pinned)
    }
}

fn snapshot(text: &str) -> io::Result<Snapshot> {
    let mut layout: toml::Table = toml::from_str(text).map_err(io::Error::other)?;
    let name = layout.remove("name").and_then(|value| match value {
        toml::Value::String(name) if !name.trim().is_empty() => Some(name),
        _ => None,
    });
    let pinned = layout.remove("pinned") == Some(toml::Value::Boolean(true));
    Ok(Snapshot {
        name,
        pinned,
        layout,
    })
}

pub(super) fn entries(directory: &Path) -> Result<Vec<Entry>, String> {
    let mut paths = snapshots(directory).map_err(|error| at(directory, error))?;
    paths.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    Ok(paths
        .into_iter()
        .map(|(_, path)| Entry {
            timestamp: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            snapshot: fs::read_to_string(&path)
                .and_then(|text| snapshot(&text))
                .map_err(|error| at(&path, error)),
            path,
        })
        .collect())
}

pub(super) fn save(directory: &Path, layout: &Layout) -> Result<(), String> {
    save_text(
        directory,
        &crate::log::local_timestamp(),
        &file::write(layout),
        None,
    )
    .map_err(|error| at(directory, error))
}

pub(super) fn name_layout(directory: &Path, layout: &Layout, name: &str) -> Result<(), String> {
    save_text(
        directory,
        &crate::log::local_timestamp(),
        &file::write(layout),
        Some(name),
    )
    .map_err(|error| at(directory, error))
}

pub(super) fn original_entry<'a>(entries: &'a [Entry], layout: &Layout) -> Option<&'a Entry> {
    let snapshot = snapshot(&file::write(layout)).ok()?;
    entries.iter().rev().find(|entry| {
        entry
            .snapshot
            .as_ref()
            .is_ok_and(|saved| saved.layout == snapshot.layout)
    })
}

pub(super) fn rename(directory: &Path, entry: &Entry, name: &str) -> Result<(), String> {
    let _lock = lock(directory).map_err(|error| at(directory, error))?;
    let current = fs::read_to_string(&entry.path).map_err(|error| at(&entry.path, error))?;
    replace_name(&entry.path, &current, name).map_err(|error| at(&entry.path, error))
}

pub(super) fn set_pinned(directory: &Path, entry: &Entry, pinned: bool) -> Result<(), String> {
    let _lock = lock(directory).map_err(|error| at(directory, error))?;
    let current = fs::read_to_string(&entry.path).map_err(|error| at(&entry.path, error))?;
    with_metadata(&current, "pinned", pinned.into(), !pinned)
        .and_then(|updated| replace(&entry.path, &current, &updated))
        .map_err(|error| at(&entry.path, error))
}

fn lock(directory: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(directory)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(directory.join(".lock"))?;
    lock.lock()?;
    Ok(lock)
}

fn save_text(directory: &Path, stamp: &str, text: &str, name: Option<&str>) -> io::Result<()> {
    let content = snapshot(text)?.layout;
    let _lock = lock(directory)?;
    let mut paths = snapshots(directory)?;
    paths.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut sequence = 0;
    for ((existing_stamp, index), path) in paths {
        if existing_stamp == stamp {
            sequence = sequence.max(index);
        }
        let saved = fs::read_to_string(&path)?;
        if snapshot(&saved).is_ok_and(|saved| saved.layout == content) {
            if let Some(name) = name {
                replace_name(&path, &saved, name)?;
            }
            return Ok(());
        }
    }
    let next = sequence
        .checked_add(1)
        .ok_or_else(|| io::Error::other("layout history sequence overflow"))?;
    let path = directory.join(format!("{stamp}_{next:03}.toml"));
    let named;
    let text = if let Some(name) = name {
        named = with_name(text, name)?;
        &named
    } else {
        text
    };
    crate::resources::publish_complete(&path, text.as_bytes(), |temporary| {
        fs::hard_link(temporary, &path)
    })
}

fn replace_name(path: &Path, text: &str, name: &str) -> io::Result<()> {
    let updated = with_name(text, name)?;
    replace(path, text, &updated)
}

fn replace(path: &Path, text: &str, updated: &str) -> io::Result<()> {
    if updated != text {
        crate::resources::publish_complete(path, updated.as_bytes(), |temporary| {
            rename_over(temporary, path)
        })?;
    }
    Ok(())
}

/// Windows denies replacing a file while another process, such as a virus scanner, holds it
/// open, which it does for some hundred milliseconds after the file is written.
fn rename_over(from: &Path, to: &Path) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match fs::rename(from, to) {
            Err(error)
                if error.kind() == ErrorKind::PermissionDenied && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            result => return result,
        }
    }
}

fn with_name(text: &str, name: &str) -> io::Result<String> {
    with_metadata(text, "name", name.into(), name.is_empty())
}

fn with_metadata(
    text: &str,
    key: &str,
    value: toml::Value,
    omit_if_absent: bool,
) -> io::Result<String> {
    let fields: std::collections::BTreeMap<String, toml::Spanned<toml::Value>> =
        toml::from_str(text).map_err(io::Error::other)?;
    if let Some(old) = fields.get(key) {
        if std::mem::discriminant(old.get_ref()) != std::mem::discriminant(&value) {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!("{key} must be a {}", value.type_str()),
            ));
        }
        if old.get_ref() == &value {
            return Ok(text.into());
        }
        let mut updated = text.to_owned();
        updated.replace_range(old.span(), &value.to_string());
        Ok(updated)
    } else if omit_if_absent {
        Ok(text.into())
    } else {
        Ok(format!("{key} = {value}\n{text}"))
    }
}

type SnapshotPath = ((String, u32), PathBuf);

fn snapshots(directory: &Path) -> io::Result<Vec<SnapshotPath>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(vec![]),
        Err(error) => return Err(error),
    };
    let mut paths = vec![];
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some((stamp, index)) = name
            .to_str()
            .and_then(|name| name.strip_suffix(".toml"))
            .and_then(|name| name.rsplit_once('_'))
        else {
            continue;
        };
        let Ok(sequence) = index.parse() else {
            continue;
        };
        if stamp.len() == 19 && index == format!("{sequence:03}") && entry.file_type()?.is_file() {
            paths.push(((stamp.into(), sequence), entry.path()));
        }
    }
    Ok(paths)
}

fn at(path: &Path, error: io::Error) -> String {
    format!("{}: {error}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_breaks_timestamp_ties_and_duplicates_keep_the_first_file() {
        let directory =
            std::env::temp_dir().join(format!("rpp-layout-history-{}", std::process::id()));
        let stamp = "2026-05-08_17-32-00";
        save_text(&directory, stamp, "[root]\nview = 'editor'\n", None).unwrap();
        save_text(&directory, stamp, "[root]\nview = 'console'\n", None).unwrap();
        save_text(
            &directory,
            "2026-05-08_17-32-01",
            "# same\n[root]\nview = \"editor\"\n",
            None,
        )
        .unwrap();
        let names: Vec<_> = entries(&directory)
            .unwrap()
            .into_iter()
            .map(|entry| entry.timestamp)
            .collect();
        assert_eq!(names, [format!("{stamp}_002"), format!("{stamp}_001")]);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn naming_a_duplicate_changes_the_oldest_file_and_preserves_its_layout_text() {
        let directory =
            std::env::temp_dir().join(format!("rpp-layout-name-{}", std::process::id()));
        let first = "2026-05-08_17-32-00";
        let later = "2026-05-08_17-32-01";
        let text = "# keep this\n[root]\nview = 'editor' # and this\n";
        save_text(&directory, first, text, None).unwrap();
        save_text(&directory, later, text, Some("普段の \"作業\"")).unwrap();
        let saved = entries(&directory).unwrap();
        assert_eq!(saved.len(), 1);
        let entry = &saved[0];
        assert_eq!(entry.timestamp, format!("{first}_001"));
        assert_eq!(entry.name(), Some("普段の \"作業\""));
        set_pinned(&directory, entry, true).unwrap();
        save_text(&directory, later, text, None).unwrap();
        rename(&directory, entry, "別の名前").unwrap();
        let updated = fs::read_to_string(&entry.path).unwrap();
        assert!(updated.ends_with(text));
        assert!(snapshot(&updated).unwrap().pinned);
        assert_eq!(
            snapshot(&updated).unwrap().name.as_deref(),
            Some("別の名前")
        );
        rename(&directory, entry, "").unwrap();
        assert_eq!(entries(&directory).unwrap()[0].name(), None);
        fs::remove_dir_all(directory).unwrap();
    }
}
