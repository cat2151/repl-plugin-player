//! Named in-memory buffers (`repl.buffers`) that scripts pass between steps, each also
//! written under its name to `debug-buffers` in the user directory so it can be opened
//! elsewhere. `audio.slice` and `render.take` read and write them by name.
pub(crate) mod preview;
mod render;
mod slice;
#[cfg(test)]
mod tests;
mod wav;

pub use render::{Channel as RenderChannel, connect, disconnect};

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const DIRECTORY: &str = "debug-buffers";

/// Whether a script is making the buffers again (`repl.buffers.setMaking`): the renders
/// stop the transport, so the pane's previews and a loop started meanwhile would sound over
/// them or break them.
pub(crate) fn making() -> bool {
    with(|store| Ok(store.making.is_some())).unwrap_or(false)
}

pub(crate) struct Store {
    directory: PathBuf,
    items: BTreeMap<String, Arc<Vec<u8>>>,
    /// Counts every put and removal, so a reader knows when to read the buffers again.
    generation: u64,
    /// While a script makes buffers again, those it makes as they were when the making began.
    making: Option<Vec<Named>>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

/// A buffer's name and bytes.
pub(crate) type Named = (String, Arc<Vec<u8>>);

fn valid(name: &str) -> Result<&str, String> {
    let bad = name.is_empty()
        || name.starts_with('.')
        || name.len() > 128
        || name.chars().any(|c| {
            matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
        });
    if bad {
        return Err(format!("Invalid buffer name: {name:?}"));
    }
    Ok(name)
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

impl Store {
    pub(crate) fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            items: BTreeMap::new(),
            generation: 0,
            making: None,
        }
    }

    /// Where `name` is written; the file exists once the buffer was put.
    pub(crate) fn path(&self, name: &str) -> Result<PathBuf, String> {
        Ok(self.directory.join(valid(name)?))
    }

    pub(crate) fn put(&mut self, name: &str, bytes: Vec<u8>) -> Result<PathBuf, String> {
        let path = self.path(name)?;
        std::fs::create_dir_all(&self.directory).map_err(io(&self.directory))?;
        std::fs::write(&path, &bytes).map_err(io(&path))?;
        self.items.insert(name.to_owned(), Arc::new(bytes));
        self.generation += 1;
        Ok(path)
    }

    pub(crate) fn get(&self, name: &str) -> Result<Arc<Vec<u8>>, String> {
        self.items
            .get(name)
            .cloned()
            .ok_or_else(|| format!("No buffer named {name:?}"))
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = (&str, usize)> {
        self.items
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.len()))
    }

    /// Removes the buffer and its file; a missing one is no error.
    pub(crate) fn remove(&mut self, name: &str) -> Result<(), String> {
        let path = self.path(name)?;
        if self.items.remove(name).is_some() {
            self.generation += 1;
        }
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(&path)(e)),
            _ => Ok(()),
        }
    }

    /// The generation and every buffer, by name.
    pub(crate) fn snapshot(&self) -> (u64, Vec<Named>) {
        let items = self.items.iter();
        let buffers = items.map(|(name, bytes)| (name.clone(), Arc::clone(bytes)));
        (self.generation, buffers.collect())
    }

    /// `names`: the buffers the making is for, every one when `None`.
    pub(crate) fn set_making(&mut self, on: bool, names: Option<&[String]>) {
        self.making = on.then(|| {
            let mut before = self.snapshot().1;
            before.retain(|(name, _)| names.is_none_or(|names| names.contains(name)));
            before
        });
    }

    /// While a making runs, the buffers it has not put again since it began.
    pub(crate) fn unmade(&self) -> Option<Vec<String>> {
        let before = self.making.as_ref()?;
        let kept = before.iter().filter(|(name, bytes)| {
            (self.items.get(name)).is_some_and(|now| Arc::ptr_eq(now, bytes))
        });
        Some(kept.map(|(name, _)| name.clone()).collect())
    }

    /// Removes every buffer and the files they were written to.
    pub(crate) fn clear(&mut self) -> Result<(), String> {
        let names: Vec<String> = self.items.keys().cloned().collect();
        names.iter().try_for_each(|name| self.remove(name))
    }

    /// Names of the files in the directory, buffers or not (an earlier session's included).
    pub(crate) fn files(&self) -> Result<Vec<String>, String> {
        match std::fs::read_dir(&self.directory) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(io(&self.directory)(e)),
            Ok(entries) => Ok(entries
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .collect()),
        }
    }
}

/// Runs `f` on the store in `%LOCALAPPDATA%\repl-plugin-player\debug-buffers`.
pub(crate) fn with<T>(f: impl FnOnce(&mut Store) -> Result<T, String>) -> Result<T, String> {
    let mut store = STORE.lock().map_err(|e| e.to_string())?;
    if store.is_none() {
        *store = Some(Store::new(
            crate::resources::user_directory()?.join(DIRECTORY),
        ));
    }
    f(store.as_mut().expect("set above"))
}

fn argument<'a>(input: &'a Value, key: &str) -> Result<&'a str, String> {
    input[key]
        .as_str()
        .ok_or_else(|| format!("Expected a string {key}"))
}

pub fn dispatch(api: &str, input: &Value) -> Result<Value, String> {
    let name = || argument(input, "name");
    match api {
        "buffers.put" => {
            let bytes: Vec<u8> =
                serde_json::from_value(input["bytes"].clone()).map_err(|e| e.to_string())?;
            with(|store| store.put(name()?, bytes)).map(|path| json!(path))
        }
        "buffers.get" => with(|store| store.get(name()?)).map(|bytes| json!(*bytes)),
        "buffers.path" => with(|store| {
            store.get(name()?)?;
            store.path(name()?)
        })
        .map(|path| json!(path)),
        "buffers.list" => with(|store| {
            Ok(json!(
                store
                    .names()
                    .map(|(name, size)| json!({"name":name,"size":size}))
                    .collect::<Vec<_>>()
            ))
        }),
        "buffers.remove" => with(|store| store.remove(name()?)).map(|()| Value::Null),
        "buffers.clear" => with(Store::clear).map(|()| Value::Null),
        "buffers.preview" => preview::start(name()?).map(|()| Value::Null),
        "buffers.stopPreview" => {
            preview::stop();
            Ok(Value::Null)
        }
        "buffers.making" => Ok(json!(making())),
        "buffers.setMaking" => {
            let on = input["on"].as_bool().ok_or("Expected a boolean on")?;
            let names: Option<Vec<String>> =
                serde_json::from_value(input["names"].clone()).map_err(|e| e.to_string())?;
            with(|store| {
                store.set_making(on, names.as_deref());
                Ok(Value::Null)
            })
        }
        "audio.slice" => with(|store| {
            slice::run(
                store,
                argument(input, "wav")?,
                argument(input, "midi")?,
                argument(input, "prefix")?,
            )
        })
        .map(|names| json!(names)),
        "render.take" => render::take(argument(input, "output")?, input["midi"].as_str()),
        "render.heard" => render::heard(argument(input, "midi")?),
        other => Err(format!("Unknown buffers API: {other}")),
    }
}
