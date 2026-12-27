//! Host callbacks only register data. The normal egui frame accesses parameters.
use crate::{
    graph_scopes::Input as ScopeInput,
    i18n::{render, t},
};
use repl_extension_api::audio::Endpoint;
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, VecDeque},
};

mod extension_input;
use extension_input::extension_input;
mod extension_panes;
pub(crate) use extension_panes::{ExtensionAction, set_extension_panes, take_extension_actions};
pub(crate) mod layout;
mod parameter;
mod text_input;
mod view;
pub use parameter::{Parameter, Parameters};
pub use view::Renderer;
pub(crate) mod choices;
pub mod regression;
pub mod surface;

#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    pub instance: i32,
    pub parameter: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub binding: Option<Binding>,
    /// A `choice` widget's options, the selected index and whether they are buttons
    /// in a row instead of a dropdown.
    pub options: Vec<String>,
    pub value: usize,
    pub segmented: bool,
    pub text: Option<text_input::TextInput>,
}
#[derive(Clone, Debug)]
pub struct Window {
    pub id: String,
    pub title: String,
    pub widgets: Vec<Widget>,
    pub revision: u64,
}
/// A modal notice with only an OK button, shown in the order given.
#[derive(Clone, Debug, PartialEq)]
pub struct Dialog {
    pub title: String,
    pub text: String,
}

pub struct ExtensionRequest {
    pub view: String,
    pub instance: String,
    pub input: Option<ExtensionInput>,
}

/// What a pane opened by a script starts with.
pub enum ExtensionInput {
    Scope(ScopeInput),
    Comparison([Endpoint; 2]),
    /// The track id `builtin/note-flow` and `builtin/event-list` follow.
    Track(String),
    /// The track id and measure `builtin/step-sequencer` shows, and the rows it lists as
    /// `repl.stepSequencer.select` takes them.
    StepSequencer {
        track: String,
        measure: Option<u32>,
        notes: serde_json::Value,
    },
}

#[derive(Default)]
struct Registry {
    enabled: bool,
    enabled_extensions: Vec<String>,
    extension_panes: extension_panes::State,
    /// The views `repl.ui.enableExtension` turned on, for the GUI to save and to add to
    /// its layout.
    extension_enables: Vec<String>,
    restart_requested: bool,
    recording_monitor: bool,
    layout_list: Option<layout::List>,
    /// The fixed pane `repl.ui.showPane` asked to bring to the front, by its name there.
    shown_pane: Option<String>,
    /// `repl.ui.closeAllPanes` was called since the GUI last looked.
    close_all_panes: bool,
    layout_request: Option<layout::Request>,
    revision: u64,
    windows: BTreeMap<String, Window>,
    dialogs: VecDeque<Dialog>,
    choices: Option<choices::Choices>,
}
thread_local! { static REGISTRY: RefCell<Registry> = RefCell::default(); }

pub fn enable(enabled: bool) {
    surface::clear();
    REGISTRY.with_borrow_mut(|registry| {
        registry.enabled = enabled;
        registry.extension_panes = extension_panes::State::default();
        if registry.recording_monitor {
            crate::recording::close_monitor();
        }
        registry.recording_monitor = false;
        registry.layout_list = None;
        registry.shown_pane = None;
        registry.close_all_panes = false;
        registry.layout_request = None;
        crate::gui::pattern_song::requests::clear();
        registry.windows.clear();
        registry.dialogs.clear();
        registry.choices = None;
    });
}

pub fn set_enabled_extensions(extensions: &[String]) {
    REGISTRY.with_borrow_mut(|registry| registry.enabled_extensions = extensions.to_vec());
}

pub(crate) fn take_layout_list_request() -> Option<layout::List> {
    REGISTRY.with_borrow_mut(|registry| registry.layout_list.take())
}

/// The fixed panes `repl.ui.showPane` brings to the front, by their layout views; it also
/// takes an enabled extension's view.
pub(crate) const SHOWABLE_PANES: [&str; 7] = [
    "editor",
    "main",
    "timeline",
    "console",
    "scope",
    "log",
    "reference",
];

pub(crate) fn take_close_all_panes() -> bool {
    REGISTRY.with_borrow_mut(|registry| std::mem::take(&mut registry.close_all_panes))
}

pub(crate) fn take_shown_pane() -> Option<String> {
    REGISTRY.with_borrow_mut(|registry| registry.shown_pane.take())
}

pub(crate) fn take_layout_request() -> Option<layout::Request> {
    REGISTRY.with_borrow_mut(|registry| registry.layout_request.take())
}

pub fn take_extension_enables() -> Vec<String> {
    REGISTRY.with_borrow_mut(|registry| std::mem::take(&mut registry.extension_enables))
}

pub fn restart_requested() -> bool {
    REGISTRY.with_borrow(|registry| registry.restart_requested)
}

// Keep this request through Control::close; the new process starts after eframe exits.
pub fn take_restart_request() -> bool {
    REGISTRY.with_borrow_mut(|registry| std::mem::take(&mut registry.restart_requested))
}

pub fn queue_dialog(dialog: Dialog) {
    REGISTRY.with_borrow_mut(|registry| registry.dialogs.push_back(dialog));
}

fn string(input: &Value, key: &str) -> Result<String, String> {
    input[key]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 4096)
        .map(str::to_owned)
        .ok_or_else(|| render("ui_string", &[("key", key.into())]))
}

fn identifier(input: &Value, key: &str) -> Result<i32, String> {
    input[key]
        .as_i64()
        .filter(|n| (0..=i64::from(i32::MAX)).contains(n))
        .map(|n| n as i32)
        .ok_or_else(|| render("ui_integer", &[("key", key.into())]))
}

fn definition(input: &Value) -> Result<Window, String> {
    let id = string(input, "id")?;
    let title = string(input, "title")?;
    let widgets = input["widgets"]
        .as_array()
        .filter(|a| a.len() <= 128)
        .ok_or(t("ui_widgets"))?;
    let mut ids = BTreeSet::new();
    let widgets = widgets
        .iter()
        .map(|value| {
            let id = string(value, "id")?;
            if !ids.insert(id.clone()) {
                return Err(t("ui_duplicate").into());
            }
            let kind = string(value, "type")?;
            if !matches!(
                kind.as_str(),
                "label" | "slider" | "checkbox" | "choice" | "text"
            ) {
                return Err(t("ui_type").into());
            }
            let label = string(value, "label")?;
            let (options, value_index) = if kind == "choice" {
                choices::options(value)?
            } else {
                (vec![], 0)
            };
            let binding = if matches!(kind.as_str(), "slider" | "checkbox") {
                Some(Binding {
                    instance: identifier(&value["binding"], "instanceId")?,
                    parameter: identifier(&value["binding"], "parameterId")?,
                })
            } else {
                None
            };
            let text = (kind == "text")
                .then(|| text_input::TextInput::new(value))
                .transpose()?;
            Ok(Widget {
                id,
                kind,
                label,
                binding,
                options,
                value: value_index,
                segmented: value["segmented"] == true,
                text,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(Window {
        id,
        title,
        widgets,
        revision: 0,
    })
}

pub fn dispatch(api: &str, input: &Value) -> Result<Value, String> {
    REGISTRY.with_borrow_mut(|registry| {
        if api == "ui.showPane" {
            let name = string(input, "name")?;
            let extension = crate::extension::split(&name).is_some();
            if !extension && !SHOWABLE_PANES.contains(&name.as_str()) {
                let names = SHOWABLE_PANES.join(", ");
                return Err(render("ui_pane_name", &[("names", names)]));
            }
            // Without the GUI there is no pane to show, and the rest of the cell still runs.
            if registry.enabled {
                if extension && !registry.enabled_extensions.contains(&name) {
                    let label = crate::extension::settings_label(&name);
                    return Err(render("ui_extension_disabled", &[("view", label.into())]));
                }
                registry.shown_pane = Some(name);
            }
            return Ok(Value::Null);
        }
        // Every project load calls it; without the GUI there are no panes to restore into.
        if api == "patternSong.restore" {
            if !registry.enabled {
                return Ok(Value::Null);
            }
            return crate::gui::pattern_song::requests::restore(input);
        }
        if !registry.enabled {
            let key = if api == "app.restart" {
                "app_restart_gui_only"
            } else {
                "ui_gui_only"
            };
            return Err(t(key).into());
        }
        match api {
            "app.restart" => {
                registry.restart_requested = true;
                Ok(Value::Null)
            }
            "ui.enableExtension" => {
                let view = string(input, "view")?;
                if crate::extension::split(&view).is_none() {
                    return Err(t("ui_extension_name").into());
                }
                // On at once, so the rest of the cell can open and show its panes.
                if !registry.enabled_extensions.contains(&view) {
                    registry.enabled_extensions.push(view.clone());
                    registry.extension_enables.push(view);
                }
                Ok(Value::Null)
            }
            "ui.openExtension" | "ui.listExtensionPanes" | "ui.closeExtension" => registry
                .extension_panes
                .dispatch(api, input, &registry.enabled_extensions),
            "ui.recordingMonitor.show" => {
                if !registry.recording_monitor {
                    crate::recording::open_monitor()?;
                }
                registry.recording_monitor = true;
                Ok(Value::Null)
            }
            "ui.closeAllPanes" => {
                // The script windows go at once, so a later `show` in the cell stays.
                registry.windows.clear();
                surface::clear();
                registry.close_all_panes = true;
                Ok(Value::Null)
            }
            "patternSong.replace" => crate::gui::pattern_song::requests::replace(input),
            "patternSong.play" => crate::gui::pattern_song::requests::play(),
            "ui.layoutHistory.show" => {
                registry.layout_list = Some(layout::List::History);
                Ok(Value::Null)
            }
            "ui.layoutPresets.show" => {
                registry.layout_list = Some(layout::List::Presets);
                Ok(Value::Null)
            }
            "ui.replaceLayout" => {
                registry.layout_request = Some(layout::Request::parse(
                    &input["root"],
                    &registry.enabled_extensions,
                )?);
                Ok(Value::Null)
            }
            "ui.show" => {
                let mut window = definition(&input["definition"])?;
                if registry.windows.len() >= 32 && !registry.windows.contains_key(&window.id) {
                    return Err(t("ui_limit").into());
                }
                registry.revision += 1;
                window.revision = registry.revision;
                registry.windows.insert(window.id.clone(), window);
                Ok(Value::Null)
            }
            "ui.close" => {
                let id = string(input, "id")?;
                registry.windows.remove(&id);
                surface::close(&id);
                Ok(Value::Null)
            }
            "ui.poll" => Ok(poll(registry.windows.get(&string(input, "id")?))),
            "ui.setTextInvalid" => text_input::set_invalid(&mut registry.windows, input),
            "ui.surface.show" => surface::register(&input["definition"]),
            "ui.surface.poll" => Ok(surface::poll(&string(input, "id")?)),
            "ui.surface.update" => {
                surface::update(&string(input, "id")?, &input["regions"]).map(|()| Value::Null)
            }
            "ui.surface.setTitle" => {
                let instance = input["padGainInstance"]
                    .as_i64()
                    .and_then(|id| i32::try_from(id).ok())
                    .filter(|&id| id >= 0);
                surface::set_title(&string(input, "id")?, string(input, "title")?, instance);
                Ok(Value::Null)
            }
            "ui.dialog" => {
                registry.dialogs.push_back(Dialog {
                    title: string(input, "title")?,
                    text: string(input, "text")?,
                });
                Ok(Value::Null)
            }
            api if api.starts_with("ui.choices.") => {
                choices::dispatch(&mut registry.choices, api, input)
            }
            _ => Err(t("ui_type").into()),
        }
    })
}

pub fn recording_monitor_open() -> bool {
    REGISTRY.with_borrow(|registry| registry.recording_monitor)
}

pub fn close_recording_monitor() {
    REGISTRY.with_borrow_mut(|registry| registry.recording_monitor = false);
    crate::recording::close_monitor();
}

/// Every registered window, copied so that no borrow is held while entering JS.
pub fn snapshot() -> Vec<Window> {
    REGISTRY.with_borrow(|r| r.windows.values().cloned().collect())
}
/// The oldest dialog not yet shown.
pub fn take_dialog() -> Option<Dialog> {
    REGISTRY.with_borrow_mut(|r| r.dialogs.pop_front())
}
/// `{open, values}`: selected indices and submitted text by widget id.
fn poll(window: Option<&Window>) -> Value {
    let values: serde_json::Map<_, _> = (window.iter())
        .flat_map(|window| &window.widgets)
        .filter_map(|widget| {
            let value = match widget.kind.as_str() {
                "choice" => Value::from(widget.value),
                "text" => Value::from(widget.text.as_ref()?.submitted.as_str()),
                _ => return None,
            };
            Some((widget.id.clone(), value))
        })
        .collect();
    serde_json::json!({"open": window.is_some(), "values": values})
}
/// Selects `value` of the `choice` widget unless a later `ui.show` has replaced the window.
pub fn choose(window: &Window, widget: &str, value: usize) {
    edit_widget(window, widget, |widget| {
        if value < widget.options.len() {
            widget.value = value;
        }
    });
}

fn edit_widget(window: &Window, widget: &str, edit: impl FnOnce(&mut Widget)) {
    REGISTRY.with_borrow_mut(|r| {
        let current = (r.windows.get_mut(&window.id)).filter(|w| w.revision == window.revision);
        let widget = current.and_then(|w| w.widgets.iter_mut().find(|w| w.id == widget));
        if let Some(widget) = widget {
            edit(widget);
        }
    });
}
/// Removes the window unless a later `ui.show` has replaced it.
pub fn close(window: &Window) {
    REGISTRY.with_borrow_mut(|r| {
        if r.windows
            .get(&window.id)
            .is_some_and(|w| w.revision == window.revision)
        {
            r.windows.remove(&window.id);
        }
    });
}

#[cfg(test)]
mod tests;
