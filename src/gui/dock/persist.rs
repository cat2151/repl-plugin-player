//! Keeps the layout equal to its source: `layout-auto.toml`, which the app writes when
//! the layout changes, or the `[layout]` of `config.toml`, which only the user writes.
//! An edit of the source is applied. While it does not read, nothing is written, so the
//! user's text stays until it is fixed.
use super::collapse::saved;
use super::{Layout, Pane, file};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(500);

pub(in crate::gui) struct LayoutFile {
    path: PathBuf,
    /// `layout-auto.toml`, read and written; else `config.toml`, only read.
    auto: bool,
    /// The file's text as last read or written.
    text: Option<String>,
    last: Instant,
    /// Why the file's text is not the layout; empty when it is.
    pub error: String,
}

impl LayoutFile {
    pub(in crate::gui) fn is_auto(&self) -> bool {
        self.auto
    }

    pub(super) fn history_directory(&self) -> PathBuf {
        self.path.with_file_name("layouts")
    }

    pub(super) fn check_history(&self) -> Result<(), String> {
        if !self.auto {
            return Err(crate::i18n::t("layout_history_auto_only").into());
        }
        if !self.error.is_empty() {
            return Err(self.error.clone());
        }
        Ok(())
    }

    pub(super) fn confirm(&mut self, original: &Layout, preview: &Layout) -> Result<(), String> {
        self.check_history()?;
        super::history::save(&self.history_directory(), original)?;
        match std::fs::read_to_string(&self.path) {
            Ok(current) if self.text.as_ref() != Some(&current) => {
                return Err(crate::i18n::t("layout_history_source_changed").into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", self.path.display())),
        }
        let text = saved::write(preview);
        crate::resources::write_replacing(&self.path, text.as_bytes())?;
        self.text = Some(text);
        Ok(())
    }

    pub(super) fn confirm_script_change(
        &mut self,
        original: &Layout,
        next: &Layout,
    ) -> Result<(), String> {
        if self.auto {
            self.confirm(original, next)?;
        }
        Ok(())
    }

    pub(in crate::gui) fn finish(&mut self, layout: &Layout) -> Result<(), String> {
        if self.auto && self.error.is_empty() {
            let archive = super::history::save(&self.history_directory(), layout);
            self.save(layout);
            archive?;
            self.check_history()?;
        }
        Ok(())
    }

    /// The source in the user `directory` and the layout it holds with the enabled
    /// `extensions`, or the first layout when it is absent or does not read.
    pub fn open(directory: &Path, auto: bool, extensions: &[String]) -> (Self, Layout) {
        let name = if auto {
            "layout-auto.toml"
        } else {
            "config.toml"
        };
        let mut file = Self {
            path: directory.join(name),
            auto,
            text: None,
            last: Instant::now(),
            error: String::new(),
        };
        let mut layout = super::initial(extensions);
        file.read(&mut layout);
        (file, layout)
    }

    /// Changes to the other source and takes its layout, every window's place included;
    /// `layout-auto.toml` is written first, so it keeps the layout it was left with.
    pub fn switch(&mut self, layout: &mut Layout) {
        self.save(layout);
        let directory = self.path.parent().unwrap_or(&self.path).to_owned();
        let (file, read) = Self::open(&directory, !self.auto, &layout.extensions);
        apply(layout, read);
        layout.switched = true;
        *self = file;
    }

    /// When the poll is due, reports whether it loaded a new layout. The caller
    /// saves after applying input changes so the written placement and inputs agree.
    pub fn poll(&mut self, layout: &mut Layout) -> Option<bool> {
        if self.last.elapsed() >= POLL {
            self.last = Instant::now();
            return Some(self.read(layout));
        }
        None
    }

    /// Writes the layout to `layout-auto.toml` unless it is not read; on exit and every
    /// poll.
    pub fn save(&mut self, layout: &Layout) {
        if !self.auto || !self.error.is_empty() {
            return;
        }
        let text = saved::write(layout);
        if self.text.as_ref() != Some(&text) {
            let result = crate::resources::write_replacing(&self.path, text.as_bytes());
            match result {
                Ok(()) => self.text = Some(text),
                Err(error) => self.error = self.message(error.to_string()),
            }
        }
    }

    /// Applies the file when its text changed since it was last read or written.
    fn read(&mut self, layout: &mut Layout) -> bool {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return false,
            Err(error) => {
                self.error = self.message(error.to_string());
                return false;
            }
        };
        if self.text.as_ref() == Some(&text) {
            return false;
        }
        let extensions = &layout.extensions;
        let read = if self.auto {
            saved::read(&text, extensions)
        } else {
            in_config(&text, extensions)
        };
        let read = read.and_then(resolve);
        self.text = Some(text);
        match read {
            Ok(mut read) => {
                if !self.auto {
                    read.surfaces = layout.surfaces.clone();
                }
                apply(layout, read);
                self.error.clear();
                true
            }
            Err(error) => {
                self.error = self.message(error);
                false
            }
        }
    }

    fn message(&self, error: String) -> String {
        let file = self.path.file_name().unwrap_or_default();
        let file = file.to_string_lossy().into_owned();
        crate::i18n::render("layout_error", &[("file", file), ("error", error)])
    }
}

/// The `[layout]` of `config.toml`; without it, the first layout. The main window is
/// `[window]`, whose errors `config::read` reports at startup.
fn in_config(text: &str, extensions: &[String]) -> Result<Layout, String> {
    let root: toml::Table = toml::from_str(text).map_err(|error| error.to_string())?;
    let mut layout = match root.get("layout") {
        None => super::initial(extensions),
        Some(toml::Value::Table(layout)) => file::read_table(layout, extensions)?,
        Some(_) => {
            return Err(crate::i18n::render(
                "layout_key",
                &[("key", "layout".into())],
            ));
        }
    };
    layout.main = crate::config::parse(text).0.window;
    Ok(layout)
}

/// Takes the read layout; transient panes keep being floating or docked.
pub(super) fn apply(layout: &mut Layout, read: Layout) {
    let old = std::mem::replace(layout, read);
    for float in old.floating {
        if float.panes().iter().all(Pane::is_transient) {
            layout.floating.push(float);
        }
    }
    for (_, tile) in old.tree.tiles.iter() {
        if let egui_tiles::Tile::Pane(pane) = tile
            && pane.is_transient()
        {
            layout.dock(pane.clone());
        }
    }
}

pub(super) fn resolve(mut layout: Layout) -> Result<Layout, String> {
    layout.resolved = super::monitor::resolve_all(&layout.monitor)?;
    Ok(layout)
}

#[cfg(test)]
#[path = "persist_tests.rs"]
mod tests;
