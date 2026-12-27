//! The one sforzando instance no track holds (ADR 0088). While it lives, the plugin shares the
//! samples it read with the instances of the same sfz made after it, which then load in no time.
//! It has to have read them whole: the others take over its streaming too.
use super::{clap, sforzando};
use std::{cell::RefCell, path::Path};

struct Held {
    plugin_id: String,
    sounds: Vec<[Option<String>; 3]>,
    /// The snippet it is held for.
    snippet: String,
}

thread_local! {
    /// What `uapmd_host.dll` keeps, on the control thread.
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
}

/// Holds an instance that loaded the sforzando state in `file` in place of the one before,
/// which stays when it plays the same sfz. Whether one was made.
pub(crate) fn hold(
    format: &str,
    plugin_id: &str,
    file: &Path,
    snippet: &str,
) -> Result<bool, String> {
    let state = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let sounds = sforzando::sounds(&state)?;
    let same = HELD.with_borrow_mut(|held| {
        let held = held
            .as_mut()
            .filter(|held| held.plugin_id == plugin_id && held.sounds == sounds);
        held.map(|held| held.snippet = snippet.into()).is_some()
    });
    if same {
        return Ok(false);
    }
    forget();
    clap::hold(format, plugin_id, &state)?;
    HELD.set(Some(Held {
        plugin_id: plugin_id.into(),
        sounds,
        snippet: snippet.into(),
    }));
    Ok(true)
}

pub(crate) fn release() {
    if HELD.take().is_some() {
        clap::release();
    }
}

/// Lets the instance go unless it is held for the picked snippet `name`, about to run.
pub(crate) fn snippet_runs(name: &str) {
    if HELD.with_borrow(|held| held.as_ref().is_some_and(|held| held.snippet != name)) {
        release();
    }
}

/// The host let the instance go, or is about to.
pub(super) fn forget() {
    HELD.set(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_when_another_snippet_runs() {
        HELD.set(Some(Held {
            plugin_id: "id".into(),
            sounds: Vec::new(),
            snippet: "try-amen-break".into(),
        }));
        snippet_runs("try-amen-break");
        assert!(HELD.with_borrow(Option::is_some));
        snippet_runs("play");
        assert!(HELD.with_borrow(Option::is_none));
    }
}
