//! Host callbacks only register data. The normal egui frame accesses parameters.
use crate::{
    graph_scopes::Input as ScopeInput,
    i18n::{render, t},
};
use repl_extension_api::audio::{Direction, Endpoint};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, VecDeque},
};

mod view;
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
    /// The track id `builtin/note-flow` follows.
    Track(String),
}

pub struct EnableExtension {
    pub view: String,
    pub notice: Dialog,
}

#[derive(Default)]
struct Registry {
    enabled: bool,
    enabled_extensions: Vec<String>,
    extension_requests: Vec<ExtensionRequest>,
    extension_enables: BTreeMap<String, Dialog>,
    restart_requested: bool,
    recording_monitor: bool,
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
        registry.extension_requests.clear();
        registry.extension_enables.clear();
        if registry.recording_monitor {
            crate::recording::close_monitor();
        }
        registry.recording_monitor = false;
        registry.windows.clear();
        registry.dialogs.clear();
        registry.choices = None;
    });
}

pub fn set_enabled_extensions(extensions: &[String]) {
    REGISTRY.with_borrow_mut(|registry| registry.enabled_extensions = extensions.to_vec());
}

pub fn take_extension_requests() -> Vec<ExtensionRequest> {
    REGISTRY.with_borrow_mut(|registry| std::mem::take(&mut registry.extension_requests))
}

pub fn take_extension_enables() -> impl Iterator<Item = EnableExtension> {
    REGISTRY
        .with_borrow_mut(|registry| std::mem::take(&mut registry.extension_enables))
        .into_iter()
        .map(|(view, notice)| EnableExtension { view, notice })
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

fn extension_input(view: &str, input: &Value) -> Result<Option<ExtensionInput>, String> {
    if input.is_null() {
        return Ok(None);
    }
    match view {
        "builtin/scope" | "builtin/spectrum" | "builtin/lissajous" | "builtin/spectrogram" => {
            scope_input(input).map(|input| Some(ExtensionInput::Scope(input)))
        }
        "builtin/note-flow" => Ok(Some(ExtensionInput::Track(string(input, "trackId")?))),
        _ => Err(t("ui_extension_input").into()),
    }
}

fn scope_input(input: &Value) -> Result<ScopeInput, String> {
    let direction = match input["direction"].as_str() {
        Some("input") => Direction::Input,
        Some("output") => Direction::Output,
        _ => return Err(t("ui_scope_direction").into()),
    };
    Ok(ScopeInput {
        endpoint: Endpoint {
            track_id: string(input, "trackId")?,
            node_id: Some(string(input, "nodeId")?),
            direction,
            bus: identifier(input, "bus")? as u32,
        },
        midi_node_id: input
            .get("midiNodeId")
            .map(|_| string(input, "midiNodeId"))
            .transpose()?,
    })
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
            if !matches!(kind.as_str(), "label" | "slider" | "checkbox" | "choice") {
                return Err(t("ui_type").into());
            }
            let label = string(value, "label")?;
            let (options, value_index) = if kind == "choice" {
                choices::options(value)?
            } else {
                (vec![], 0)
            };
            let binding = if kind == "label" || kind == "choice" {
                None
            } else {
                Some(Binding {
                    instance: identifier(&value["binding"], "instanceId")?,
                    parameter: identifier(&value["binding"], "parameterId")?,
                })
            };
            Ok(Widget {
                id,
                kind,
                label,
                binding,
                options,
                value: value_index,
                segmented: value["segmented"] == true,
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
                let active = registry.enabled_extensions.contains(&view);
                if !active {
                    let notice = Dialog {
                        title: string(&input["notice"], "title")?,
                        text: string(&input["notice"], "text")?,
                    };
                    registry.extension_enables.insert(view, notice);
                }
                Ok(Value::Bool(active))
            }
            "ui.openExtension" => {
                let view = string(input, "view")?;
                let instance = string(input, "instance")?;
                if instance.trim().is_empty() {
                    return Err(render("ui_string", &[("key", "instance".into())]));
                }
                if !registry.enabled_extensions.contains(&view) {
                    let label = crate::extension::settings_label(&view);
                    return Err(render("ui_extension_disabled", &[("view", label.into())]));
                }
                let input = extension_input(&view, &input["input"])?;
                registry.extension_requests.push(ExtensionRequest {
                    view,
                    instance,
                    input,
                });
                Ok(Value::Null)
            }
            "ui.recordingMonitor.show" => {
                if !registry.recording_monitor {
                    crate::recording::open_monitor()?;
                }
                registry.recording_monitor = true;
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
            "ui.surface.show" => surface::register(&input["definition"]),
            "ui.surface.poll" => Ok(surface::poll(&string(input, "id")?)),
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
/// `{open, values}`: the selected index of each `choice` widget by its id.
fn poll(window: Option<&Window>) -> Value {
    let values: serde_json::Map<_, _> = (window.iter())
        .flat_map(|window| &window.widgets)
        .filter(|widget| widget.kind == "choice")
        .map(|widget| (widget.id.clone(), Value::from(widget.value)))
        .collect();
    serde_json::json!({"open": window.is_some(), "values": values})
}
/// Selects `value` of the `choice` widget unless a later `ui.show` has replaced the window.
pub fn choose(window: &Window, widget: &str, value: usize) {
    REGISTRY.with_borrow_mut(|r| {
        let current = (r.windows.get_mut(&window.id)).filter(|w| w.revision == window.revision);
        let widget = current.and_then(|w| w.widgets.iter_mut().find(|w| w.id == widget));
        if let Some(widget) = widget.filter(|widget| value < widget.options.len()) {
            widget.value = value;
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

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub fingerprint: Value,
    pub min: f64,
    pub max: f64,
    pub discrete: bool,
    pub readonly: bool,
    pub value: f64,
}

pub trait Parameters {
    fn parameter(&mut self, binding: &Binding) -> Result<Parameter, String>;
    fn set(&mut self, binding: &Binding, value: f64) -> Result<(), String>;
}

impl Parameters for crate::control::Control {
    fn parameter(&mut self, binding: &Binding) -> Result<Parameter, String> {
        let info = self.parameter_safety(binding.instance, binding.parameter)?;
        let value = self.eval(
            &format!(
                "uapmd.instance({}).getParameterValue({})",
                binding.instance, binding.parameter
            ),
            "script UI read",
        )?;
        let value: f64 = serde_json::from_str(&value).map_err(|e| e.to_string())?;
        let min = info["min"].as_f64().ok_or(t("ui_metadata"))?;
        let max = info["max"].as_f64().ok_or(t("ui_metadata"))?;
        if !min.is_finite()
            || !max.is_finite()
            || min >= max
            || !value.is_finite()
            || value < min
            || value > max
        {
            return Err(t("ui_metadata").into());
        }
        Ok(Parameter {
            min,
            max,
            value,
            readonly: info["readonly"] != false,
            discrete: info["discrete"] == true,
            fingerprint: info,
        })
    }
    fn set(&mut self, binding: &Binding, value: f64) -> Result<(), String> {
        let current = self.parameter(binding)?;
        if current.readonly
            || !value.is_finite()
            || value < current.min
            || value > current.max
            || (current.discrete && value.fract() != 0.0)
        {
            return Err(t("ui_metadata").into());
        }
        self.eval(
            &format!(
                "uapmd.instance({}).setParameterValue({}, {})",
                binding.instance, binding.parameter, value
            ),
            "script UI write",
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
