//! One GUI per user directory unless `status.json` allows more: GUIs of one directory
//! share `layout-auto.toml`, and each writes its own layout back over the others'.
//! The lock is a file opened without sharing, so the OS frees it when the process ends.
use std::{fs::File, os::windows::fs::OpenOptionsExt, path::Path};

const LOCK: &str = "gui.lock";
const ERROR_SHARING_VIOLATION: i32 = 32;

/// Held while the GUI runs; without the lock when another GUI holds it or there is no
/// user directory.
pub struct Guard {
    _lock: Option<File>,
    /// Another GUI of the user directory runs beside this one.
    pub shared: bool,
}

/// The guard of this GUI, or `None` when another GUI of the user directory runs and
/// `status.json` does not allow a second one.
pub fn start() -> Result<Option<Guard>, String> {
    let Ok(directory) = crate::resources::user_directory() else {
        return Ok(Some(Guard {
            _lock: None,
            shared: false,
        }));
    };
    let lock = lock(&directory)?;
    let shared = lock.is_none();
    let allowed =
        || crate::status::path().is_ok_and(|path| crate::status::multiple_instances(&path));
    Ok((!shared || allowed()).then_some(Guard {
        _lock: lock,
        shared,
    }))
}

/// What a GUI beside another one breaks, shown in its middle.
pub fn warning() -> crate::script_ui::Dialog {
    crate::script_ui::Dialog {
        title: crate::i18n::t("multiple_instances_title").into(),
        text: crate::i18n::t("multiple_instances_text").into(),
    }
}

/// The lock file of `directory`, or `None` while another process holds it.
fn lock(directory: &Path) -> Result<Option<File>, String> {
    let path = directory.join(LOCK);
    let error = |error: std::io::Error| format!("{}: {error}", path.display());
    std::fs::create_dir_all(directory).map_err(error)?;
    let opened = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(&path);
    match opened {
        Ok(file) => Ok(Some(file)),
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => Ok(None),
        Err(e) => Err(error(e)),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_second_lock_of_one_directory_waits_until_the_first_is_dropped() {
        let directory =
            std::env::temp_dir().join(format!("rpp-single-instance-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let first = super::lock(&directory).unwrap();
        assert!(first.is_some());
        assert!(super::lock(&directory).unwrap().is_none());
        drop(first);
        assert!(super::lock(&directory).unwrap().is_some());
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
