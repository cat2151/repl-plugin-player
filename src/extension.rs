//! Extension DLLs (`extensions/<dll>`), each loaded the first time one of its panes is in
//! the layout or drawn. A pane is named `<dll>/<pane>`.
use eframe::egui;
use libloading::Library;
use repl_extension_api::{EGUI_TYPE_ID, Extension, Frame, LIST, List, Update};
use std::any::TypeId;
use std::collections::BTreeMap;

pub const TRACK_SCALES: &str = "builtin/track-scales";
pub const TRACK_OVERVIEW: &str = "builtin/track-overview";
pub const SIGNAL_GRAPH: &str = "builtin/signal-graph";
pub const SPECTRUM: &str = "builtin/spectrum";
pub const EVENT_LIST: &str = "builtin/event-list";
pub const STEP_SEQUENCER: &str = "builtin/step-sequencer";
pub const PATTERN_LIST: &str = "builtin/pattern-list";
pub const SONG: &str = "builtin/song";
pub const PATTERN_SEQUENCER: &str = "builtin/pattern-sequencer";
pub const MASCOT: &str = "builtin/mascot";
pub const VOICEVOX: &str = "builtin/voicevox";
pub const BREAKBEAT: &str = "builtin/breakbeat";
pub const EFFECT_COMPARISONS: [&str; 4] = [
    "builtin/spectrum-overlay",
    "builtin/spectrum-delta",
    "builtin/lissajous-overlay",
    "builtin/gain-delta",
];
pub const EFFECT_DIFF_INSTANCE: &str = "effect-diff";

pub fn is_pane_closable(view: &str, instance: Option<&str>) -> bool {
    instance.is_some() || matches!(view, SIGNAL_GRAPH | MASCOT)
}

/// The load result of every DLL loaded so far, by DLL name.
#[derive(Default)]
pub struct Extensions {
    loaded: BTreeMap<String, Result<&'static [Extension], String>>,
    exited: bool,
}

/// Dropping the app without `exit` (a test's app) still stops what the DLLs started,
/// such as a server process.
impl Drop for Extensions {
    fn drop(&mut self) {
        self.exit();
    }
}

/// `<dll>/<pane>` as its two parts, when both are there and neither has a `/`.
pub fn split(name: &str) -> Option<(&str, &str)> {
    let (dll, pane) = name.split_once('/')?;
    (!dll.is_empty() && !pane.is_empty() && !pane.contains('/')).then_some((dll, pane))
}

/// The pane's title, defaulting to the part after `/`.
pub fn title(name: &str) -> &str {
    match name {
        "builtin/scope" => crate::i18n::t("pane_scope"),
        "builtin/note-flow" => crate::i18n::t("pane_note_flow"),
        EVENT_LIST => crate::i18n::t("pane_event_list"),
        STEP_SEQUENCER => crate::i18n::t("pane_step_sequencer"),
        PATTERN_SEQUENCER => crate::i18n::t("pane_pattern_sequencer"),
        TRACK_SCALES => crate::i18n::t("pane_track_scales"),
        TRACK_OVERVIEW => crate::i18n::t("pane_track_overview"),
        SIGNAL_GRAPH => crate::i18n::t("pane_signal_graph"),
        SPECTRUM => crate::i18n::t("pane_spectrum"),
        "builtin/spectrum-overlay" => crate::i18n::t("pane_spectrum_overlay"),
        "builtin/spectrum-delta" => crate::i18n::t("pane_spectrum_delta"),
        "builtin/lissajous-overlay" => crate::i18n::t("pane_lissajous_overlay"),
        "builtin/gain-delta" => crate::i18n::t("pane_gain_delta"),
        "builtin/lissajous" => crate::i18n::t("pane_lissajous"),
        "builtin/spectrogram" => crate::i18n::t("pane_spectrogram"),
        VOICEVOX => "VOICEVOX",
        BREAKBEAT => "Breakbeat",
        _ => split(name).map_or(name, |(_, pane)| pane),
    }
}

pub fn settings_label(name: &str) -> &str {
    match name {
        "builtin/scope"
        | "builtin/note-flow"
        | EVENT_LIST
        | STEP_SEQUENCER
        | PATTERN_SEQUENCER
        | TRACK_SCALES
        | TRACK_OVERVIEW
        | SIGNAL_GRAPH
        | SPECTRUM
        | "builtin/spectrum-overlay"
        | "builtin/spectrum-delta"
        | "builtin/lissajous-overlay"
        | "builtin/gain-delta"
        | "builtin/lissajous"
        | "builtin/spectrogram"
        | VOICEVOX
        | BREAKBEAT => title(name),
        _ => name,
    }
}

fn load(dll: &str) -> Result<&'static [Extension], String> {
    let path = crate::resources::extension(dll)?;
    // SAFETY: The DLL is built in this workspace with the same `egui` and
    // `repl-extension-api`, so the Rust signature of its `LIST` matches `List`.
    unsafe {
        let library = Library::new(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let list = *library.get::<List>(LIST).map_err(|e| {
            format!(
                "{}: incompatible extension API; rebuild the workspace ({e})",
                path.display()
            )
        })?;
        let egui = *library
            .get::<fn() -> TypeId>(EGUI_TYPE_ID)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if egui() != repl_extension_api::repl_egui_type_id() {
            return Err(format!(
                "{}: built with a different egui; build without -p",
                path.display()
            ));
        }
        // Never unloaded: the list, its functions and the state they store in `egui`
        // point into the DLL.
        std::mem::forget(library);
        Ok(list())
    }
}

/// The function `symbol` that DLL `dll` exports for the app's checks, from the same
/// loaded copy whose statics the panes use.
///
/// # Safety
/// `T` must be the Rust signature the DLL exports `symbol` with.
pub unsafe fn probe<T: Copy>(dll: &str, symbol: &[u8]) -> Result<T, String> {
    unsafe {
        let path = crate::resources::extension(dll)?;
        let library = Library::new(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let function = *library
            .get::<T>(symbol)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        // Kept loaded like `load`, so the statics stay while `function` is used.
        std::mem::forget(library);
        Ok(function)
    }
}

impl Extensions {
    /// Each DLL a draw asked for, with the reason it did not load.
    #[cfg(test)]
    pub fn loaded(&self) -> Vec<(&str, Result<(), &str>)> {
        let loaded = self.loaded.iter();
        loaded
            .map(|(name, result)| {
                (
                    name.as_str(),
                    result.as_ref().map(|_| ()).map_err(String::as_str),
                )
            })
            .collect()
    }

    /// The panes of DLL `dll`, loading it when no draw has yet.
    pub fn list(&mut self, dll: &str) -> Result<&'static [Extension], &str> {
        let loaded = self
            .loaded
            .entry(dll.to_owned())
            .or_insert_with(|| load(dll));
        loaded.as_ref().map(|list| *list).map_err(String::as_str)
    }

    pub fn uses_audio(&mut self, name: &str) -> bool {
        self.declares(name, |extension| extension.audio)
    }

    pub fn uses_clips(&mut self, name: &str) -> bool {
        self.declares(name, |extension| extension.clips)
    }

    pub fn uses_tracks(&mut self, name: &str) -> bool {
        self.declares(name, |extension| extension.tracks)
    }

    pub fn uses_step_sequencer(&mut self, name: &str) -> bool {
        self.declares(name, |extension| extension.step_sequencer)
    }

    pub fn uses_pattern_song(&mut self, name: &str) -> bool {
        self.declares(name, |extension| extension.pattern_song)
    }

    /// The update of each pane of the loaded DLLs that has one, by `<dll>/<pane>`.
    pub fn updates(&self) -> Vec<(String, Update)> {
        self.panes()
            .filter_map(|(dll, extension)| {
                Some((format!("{dll}/{}", extension.name), extension.update?))
            })
            .collect()
    }

    /// Tells each pane of the loaded DLLs that the app exits, the first time only.
    pub fn exit(&mut self) {
        if std::mem::replace(&mut self.exited, true) {
            return;
        }
        for exit in self.panes().filter_map(|(_, extension)| extension.exit) {
            exit();
        }
    }

    fn panes(&self) -> impl Iterator<Item = (&str, &'static Extension)> {
        (self.loaded.iter())
            .filter_map(|(dll, list)| Some((dll.as_str(), *list.as_ref().ok()?)))
            .flat_map(|(dll, list)| list.iter().map(move |extension| (dll, extension)))
    }

    fn declares(&mut self, name: &str, wants: impl Fn(&Extension) -> bool) -> bool {
        let Some((dll, pane)) = split(name) else {
            return false;
        };
        self.list(dll).is_ok_and(|entries| {
            entries
                .iter()
                .any(|extension| extension.name == pane && wants(extension))
        })
    }

    /// Draws pane `name` (`<dll>/<pane>`). When it cannot be drawn, the reason takes its
    /// place: the DLL's path and load error, or the panes the DLL does have.
    pub fn show(&mut self, name: &str, ui: &mut egui::Ui, frame: &Frame) {
        // `config.toml` enables only names that split.
        let (dll, pane) = split(name).unwrap_or((name, ""));
        let error = match self.list(dll) {
            Ok(list) => match list.iter().find(|extension| extension.name == pane) {
                Some(extension) => return (extension.show)(ui, frame),
                None => {
                    let names: Vec<_> = list
                        .iter()
                        .map(|extension| title(&format!("{dll}/{}", extension.name)).to_owned())
                        .collect();
                    crate::i18n::render(
                        "extension_missing",
                        &[
                            ("dll", dll.into()),
                            ("pane", pane.into()),
                            ("names", names.join(", ")),
                        ],
                    )
                }
            },
            Err(error) => error.to_owned(),
        };
        ui.colored_label(
            ui.visuals().error_fg_color,
            &*crate::screen_text::mask(&error),
        );
    }
}

#[cfg(test)]
pub(crate) mod tests;
