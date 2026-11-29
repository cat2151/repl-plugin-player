//! The input each extension pane reads, kept across restarts under `pane_inputs` in
//! `status.json`. Track and plugin IDs are numbered anew each run, so an input is kept by
//! its place in the project instead.
use super::Editor;
use repl_extension_api::audio::Direction;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, path::PathBuf};

const KEY: &str = "pane_inputs";

/// A pane by its view and instance.
pub(super) type PaneKey = (String, Option<String>);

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
    pub fn open(path: Option<PathBuf>) -> (Self, HashMap<PaneKey, Place>, Option<String>) {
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
    /// Takes the places `path` holds; `None` keeps them in memory only.
    pub(super) fn open_pane_inputs(&mut self, path: Option<PathBuf>) {
        let (store, places, error) = Store::open(path);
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
        self.pane_inputs = store;
        if let Some(error) = error {
            self.error = error;
        }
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
        self.scope_panes.update_sources(self.timeline.as_ref());
        (self.clip_panes).follow_places(&self.scope_panes.track_ids);
    }

    pub(super) fn save_pane_inputs(&mut self) {
        let scope = (self.scope_panes.saved.iter()).map(|(key, place)| (key, place.clone()));
        let clips =
            (self.clip_panes.saved.iter()).map(|(key, &track)| (key, Place { track, port: None }));
        if let Err(error) = self.pane_inputs.save(scope.chain(clips)) {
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

fn sort(entries: &mut [Entry]) {
    entries.sort_by(|a, b| (&a.view, &a.instance).cmp(&(&b.view, &b.instance)));
}

#[cfg(test)]
mod tests {
    use super::*;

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
