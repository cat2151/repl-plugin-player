//! Persistent input locations and session selections for extension panes.
use super::{
    dock::{picker::InputChange, Layout},
    Editor,
};
use crate::graph_scopes::Input as ScopeInput;
use eframe::egui;
use repl_extension_api::audio::Direction;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
};

pub(super) const KEY: &str = "pane_inputs";

/// A pane by its view and instance.
pub(super) type PaneKey = (String, Option<String>);
pub(super) type Inputs = BTreeMap<PaneKey, Place>;

#[derive(Clone)]
pub(super) struct Selections {
    scope: HashMap<PaneKey, ScopeInput>,
    clips: HashMap<PaneKey, String>,
    scope_places: HashMap<PaneKey, Place>,
    clip_places: HashMap<PaneKey, usize>,
    project_loads: Option<u64>,
}

/// The track's position in the project and, for an audio pane, the bus on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub track: usize,
    pub port: Option<Port>,
}

/// A bus of the track's graph; `node` is a plugin's display name and how many plugins of
/// that name come before it on the track, or `None` for the track's output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Port {
    pub node: Option<(String, usize)>,
    pub direction: Direction,
    pub bus: u32,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Entry {
    view: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    instance: Option<String>,
    track: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    node: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    nth: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    output: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bus: Option<u32>,
}

pub(super) fn read_layout(value: toml::Value) -> Result<Inputs, String> {
    let entries: Vec<Entry> = value
        .try_into()
        .map_err(|error| format!("{KEY}: {error}"))?;
    let mut inputs = Inputs::new();
    for entry in entries {
        if entry.output.is_some() != entry.bus.is_some()
            || ((entry.node.is_some() || entry.nth != 0) && entry.bus.is_none())
            || (entry.nth != 0 && entry.node.is_none())
        {
            return Err(format!("{KEY}: invalid port for {}", entry.view));
        }
        let (key, place) = entry.place();
        if inputs.insert(key.clone(), place).is_some() {
            return Err(format!("{KEY}: duplicate pane {key:?}"));
        }
    }
    Ok(inputs)
}

pub(super) fn write_layout(inputs: &Inputs) -> String {
    if inputs.is_empty() {
        return format!("{KEY} = []\n");
    }
    let entries = inputs.iter().map(|(key, place)| {
        let value = toml::Value::try_from(Entry::new(key, place)).expect("pane input is TOML");
        format!("  {value},\n")
    });
    format!("{KEY} = [\n{}]\n", entries.collect::<String>())
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Entry {
    fn new((view, instance): &PaneKey, place: &Place) -> Self {
        let port = place.port.as_ref();
        let node = port.and_then(|port| port.node.as_ref());
        Self {
            view: view.clone(),
            instance: instance.clone(),
            track: place.track,
            node: node.map(|(name, _)| name.clone()),
            nth: node.map_or(0, |&(_, nth)| nth),
            output: port.map(|port| port.direction == Direction::Output),
            bus: port.map(|port| port.bus),
        }
    }

    fn place(self) -> (PaneKey, Place) {
        let port = self.output.zip(self.bus).map(|(output, bus)| Port {
            node: self.node.map(|name| (name, self.nth)),
            direction: if output {
                Direction::Output
            } else {
                Direction::Input
            },
            bus,
        });
        let place = Place {
            track: self.track,
            port,
        };
        ((self.view, self.instance), place)
    }
}

/// Writes the places when they change; `None` keeps them in memory only.
pub(super) struct Store {
    path: Option<PathBuf>,
    written: Vec<Entry>,
}

impl Store {
    /// The places `path` holds. An entry that does not read is skipped.
    pub fn open(path: Option<PathBuf>) -> (Self, Inputs, Option<String>) {
        let (items, error) = match path.as_deref().map(crate::status::read) {
            Some(Ok(mut root)) => match root.remove(KEY) {
                Some(Value::Array(items)) => (items, None),
                _ => (vec![], None),
            },
            Some(Err(error)) => (vec![], Some(error)),
            None => (vec![], None),
        };
        let mut written: Vec<Entry> = items
            .into_iter()
            .filter_map(|item| serde_json::from_value(item).ok())
            .collect();
        sort(&mut written);
        let places = written.iter().cloned().map(Entry::place).collect();
        (Self { path, written }, places, error)
    }

    fn places(&self) -> Inputs {
        self.written.iter().cloned().map(Entry::place).collect()
    }

    /// A write that fails is not tried again until the places change.
    pub fn save<'a>(
        &mut self,
        places: impl Iterator<Item = (&'a PaneKey, Place)>,
    ) -> Result<(), String> {
        let mut entries: Vec<_> = places.map(|(key, place)| Entry::new(key, &place)).collect();
        sort(&mut entries);
        if entries == self.written {
            return Ok(());
        }
        let value = serde_json::to_value(&entries).map_err(|e| e.to_string());
        self.written = entries;
        match &self.path {
            Some(path) => crate::status::write(path, KEY, Some(value?)),
            None => Ok(()),
        }
    }
}

impl Editor {
    pub(super) fn input_selections(&self) -> Selections {
        Selections {
            scope: self.scope_panes.selections.clone(),
            clips: self.clip_panes.selections.clone(),
            scope_places: self.scope_panes.saved.clone(),
            clip_places: self.clip_panes.saved.clone(),
            project_loads: self.project_loads,
        }
    }

    pub(super) fn restore_input_selections(&mut self, selections: Selections) {
        self.scope_panes.saved = selections.scope_places;
        self.clip_panes.saved = selections.clip_places;
        if self.project_loads == selections.project_loads {
            self.scope_panes.selections = selections.scope;
            self.clip_panes.selections = selections.clips;
        } else {
            self.scope_panes.forget_selections();
            self.clip_panes.forget_selections();
        }
        self.follow_input_places();
    }

    pub(super) fn open_layout_preview(&mut self) -> Result<(), String> {
        self.follow_input_places();
        if self.uses_auto_layout() {
            self.layout.inputs = Some(self.input_places(&self.layout));
        }
        self.layout_picker
            .open(&self.layout, self.layout_file.as_ref())?;
        self.preview_inputs = Some(self.input_selections());
        Ok(())
    }

    pub(super) fn cancel_layout_preview(&mut self) {
        self.layout_picker.cancel(&mut self.layout);
        if let Some(original) = self.preview_inputs.take() {
            self.restore_input_selections(original);
        }
    }

    pub(super) fn show_layout_preview(&mut self, ctx: &egui::Context) {
        let Some(file) = &mut self.layout_file else {
            return;
        };
        match self.layout_picker.show(ctx, &mut self.layout, file) {
            InputChange::Keep => {}
            InputChange::Preview => self.load_layout_inputs(),
            InputChange::Restore => {
                if let Some(original) = self.preview_inputs.clone() {
                    self.restore_input_selections(original);
                }
            }
        }
        if !self.layout_picker.active() {
            self.preview_inputs = None;
        }
    }

    /// Takes the places `path` holds; `None` keeps them in memory only.
    pub(super) fn open_pane_inputs(&mut self, path: Option<PathBuf>) {
        let (store, _, error) = Store::open(path);
        self.pane_inputs = store;
        self.load_layout_inputs();
        if let Some(error) = error {
            self.error = error;
        }
    }

    pub(super) fn load_layout_inputs(&mut self) {
        let places = self.inputs_from_source(&self.layout);
        self.load_input_places(places);
    }

    pub(super) fn inputs_from_source(&self, layout: &Layout) -> Inputs {
        let mut places = Inputs::new();
        if !self.uses_auto_layout() {
            places = self.pane_inputs.places();
        }
        places.extend(
            layout
                .inputs
                .iter()
                .flatten()
                .map(|(k, v)| (k.clone(), v.clone())),
        );
        if self.layout_file.is_some() {
            retain_layout_panes(&mut places, layout);
        }
        places
    }

    pub(super) fn uses_auto_layout(&self) -> bool {
        self.layout_file.as_ref().is_some_and(|file| file.is_auto())
    }

    pub(super) fn load_input_places(&mut self, places: Inputs) {
        self.scope_panes.forget_selections();
        self.clip_panes.forget_selections();
        self.scope_panes.saved.clear();
        self.clip_panes.saved.clear();
        for (key, place) in places {
            match place.port {
                Some(_) => self.scope_panes.saved.insert(key, place),
                None => self
                    .clip_panes
                    .saved
                    .insert(key, place.track)
                    .map(|_| place),
            };
        }
        self.follow_input_places();
    }

    /// Points each pane at its input in the last timeline read. A loaded project reuses
    /// the track and node IDs of the tracks before it for other inputs, so after a load
    /// each pane takes the input at its saved place again.
    pub(super) fn follow_timeline(&mut self) {
        // The UAPMD JS runtime can serialize 0 as 0.0.
        let loads = (self.timeline.as_ref())
            .and_then(|timeline| timeline["projectLoads"].as_f64())
            .map(|loads| loads as u64);
        if loads.is_some() {
            if self.project_loads.is_some_and(|seen| Some(seen) != loads) {
                self.scope_panes.forget_selections();
                self.clip_panes.forget_selections();
            }
            self.project_loads = loads;
        }
        self.scope_panes
            .update_sources(self.timeline.as_ref(), self.signal_graph.as_ref());
        (self.clip_panes).follow_places(&self.scope_panes.track_ids);
    }

    pub(super) fn follow_input_places(&mut self) {
        self.scope_panes.follow_places();
        self.clip_panes.follow_places(&self.scope_panes.track_ids);
    }

    pub(super) fn input_places(&self, layout: &Layout) -> Inputs {
        let scope = (self.scope_panes.saved.iter()).map(|(key, place)| (key, place.clone()));
        let clips =
            (self.clip_panes.saved.iter()).map(|(key, &track)| (key, Place { track, port: None }));
        let mut places = scope
            .chain(clips)
            .map(|(key, place)| (key.clone(), place))
            .collect();
        retain_layout_panes(&mut places, layout);
        places
    }

    pub(super) fn save_pane_inputs(&mut self, layout: &Layout) {
        let mut places = self.input_places(layout);
        if let Some(explicit) = &layout.inputs {
            // A trial change in config mode should not come back if the override is removed.
            let saved = self.pane_inputs.places();
            for key in explicit.keys() {
                places.remove(key);
                places.extend(
                    saved
                        .get_key_value(key)
                        .map(|(k, v)| (k.clone(), v.clone())),
                );
            }
        }
        if let Err(error) = self
            .pane_inputs
            .save(places.iter().map(|(key, place)| (key, place.clone())))
        {
            self.error = error;
        }
    }

    /// The name of the input the pane reads, while it is in the project.
    pub(super) fn pane_label(&self, key: &PaneKey) -> Option<String> {
        let scope = &self.scope_panes;
        let label = (scope.label(key)).or_else(|| scope.track_label(self.clip_panes.track(key)?));
        label.map(str::to_owned)
    }
}

pub(super) fn retain_layout_panes(inputs: &mut Inputs, layout: &Layout) {
    let panes = layout.extension_instances();
    inputs.retain(|(view, id), _| panes.contains(&(view.as_str(), id.as_deref())));
}

fn sort(entries: &mut [Entry]) {
    entries.sort_by(|a, b| (&a.view, &a.instance).cmp(&(&b.view, &b.instance)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap as HashMap;

    #[test]
    fn places_are_written_when_they_change_and_read_back() {
        let directory =
            std::env::temp_dir().join(format!("rpp-pane-inputs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let path = directory.join("status.json");
        crate::status::write(&path, "easy", Some(false.into())).unwrap();
        let (mut store, places, error) = Store::open(Some(path.clone()));
        assert!(places.is_empty() && error.is_none());
        let delay = ("builtin/scope".to_owned(), Some("delay-out".to_owned()));
        let track = ("builtin/note-flow".to_owned(), None);
        let saved = HashMap::from([
            (
                delay.clone(),
                Place {
                    track: 1,
                    port: Some(Port {
                        node: Some(("Delay".into(), 1)),
                        direction: Direction::Input,
                        bus: 0,
                    }),
                },
            ),
            (
                track.clone(),
                Place {
                    track: 0,
                    port: None,
                },
            ),
        ]);
        store
            .save(saved.iter().map(|(key, place)| (key, place.clone())))
            .unwrap();
        assert_eq!(crate::status::read(&path).unwrap()["easy"], false);
        let (_, read, _) = Store::open(Some(path.clone()));
        assert_eq!(read, saved);

        std::fs::write(
            &path,
            r#"{"pane_inputs": [{"view": 3}, {"view": "a/b", "track": 2}]}"#,
        )
        .unwrap();
        let (_, read, _) = Store::open(Some(path));
        let expected = Place {
            track: 2,
            port: None,
        };
        assert_eq!(read, HashMap::from([(("a/b".into(), None), expected)]));
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
