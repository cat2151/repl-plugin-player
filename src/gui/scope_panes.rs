use super::{dock::Layout, Editor};
use crate::{graph_scopes::Input as ScopeInput, scope::Display, timeline::projection::array};
use eframe::egui;
use repl_extension_api::{
    audio::{AudioPane, Direction, Endpoint, Source, Waveform},
    Frame,
};
use serde_json::Value;
use std::{
    cell::Cell,
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};

#[derive(Default)]
pub(super) struct ScopePanes {
    sources: Vec<Source>,
    selections: HashMap<(String, Option<String>), ScopeInput>,
    paired: HashMap<ScopeInput, Option<Arc<Display>>>,
    error: Option<String>,
}

impl ScopePanes {
    pub fn update_sources(&mut self, snapshot: Option<&Value>) {
        let track = if crate::i18n::language() == "ja" {
            "トラック"
        } else {
            "Track"
        };
        self.sources.clear();
        if let Some(snapshot) = snapshot {
            for (index, entry) in array(&snapshot["tracks"]).iter().enumerate() {
                let Some(track_id) = entry["trackId"].as_str() else {
                    continue;
                };
                let label = format!("{track} {index}");
                self.sources.push(Source {
                    label: label.clone(),
                    endpoint: Endpoint {
                        track_id: track_id.into(),
                        node_id: None,
                        direction: Direction::Output,
                        bus: 0,
                    },
                });
                self.add_node_sources(entry, track_id, &label);
            }
        }
    }

    fn add_node_sources(&mut self, entry: &Value, track_id: &str, track_label: &str) {
        let nodes = array(&entry["nodes"]);
        let connections = array(&entry["graph"]["connections"]);
        for (index, node) in nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node["isPlugin"] == true)
        {
            let (Some(id), Some(name)) = (node["nodeId"].as_str(), node["displayName"].as_str())
            else {
                continue;
            };
            let repeated_name = nodes
                .iter()
                .filter(|other| other["displayName"] == name)
                .count()
                > 1;
            let label = if repeated_name {
                format!("{name} #{}", index + 1)
            } else {
                name.into()
            };
            for (side, direction, message) in [
                ("target", Direction::Input, "scope_node_input"),
                ("source", Direction::Output, "scope_node_output"),
            ] {
                let buses: BTreeSet<_> = connections
                    .iter()
                    .filter_map(|link| {
                        let end = &link[side];
                        if link["busType"] != "audio" || end["type"] != "plugin" {
                            return None;
                        }
                        let matches = end["nodeId"]
                            .as_str()
                            .filter(|id| !id.is_empty())
                            .map_or_else(
                                || {
                                    end["instanceId"].as_f64().is_some_and(|instance| {
                                        node["instanceId"].as_f64() == Some(instance)
                                    })
                                },
                                |address| address == id,
                            );
                        let bus = end["busIndex"].as_f64()?;
                        // The UAPMD JS runtime can serialize bus 0 as 0.0.
                        (matches
                            && (0.0..=f64::from(i32::MAX)).contains(&bus)
                            && bus.fract() == 0.0)
                            .then_some(bus as u32)
                    })
                    .collect();
                for bus in buses {
                    let side = crate::i18n::t(message);
                    self.sources.push(Source {
                        endpoint: Endpoint {
                            track_id: track_id.into(),
                            node_id: Some(id.into()),
                            direction,
                            bus,
                        },
                        label: format!("{track_label} · {label} · {side} {bus}"),
                    });
                }
            }
        }
    }

    pub fn apply_requests(&mut self, requests: Vec<(String, String, ScopeInput)>) {
        for (view, instance, input) in requests {
            self.selections.insert((view, Some(instance)), input);
        }
    }

    fn selected_index(&self, pane: &(String, Option<String>)) -> Option<usize> {
        let selected = self.selections.get(pane)?;
        self.sources
            .iter()
            .position(|source| source.endpoint == selected.endpoint)
    }
}

impl Editor {
    pub(super) fn prepare_scope_displays(&mut self) {
        let panes = &mut self.scope_panes;
        panes.paired.clear();
        let Some(scopes) = self
            .control
            .as_mut()
            .and_then(crate::control::Control::graph_scopes)
        else {
            return;
        };
        let selected: HashSet<_> = panes
            .selections
            .values()
            .filter(|input| {
                input.endpoint.node_id.is_some()
                    && panes
                        .sources
                        .iter()
                        .any(|source| source.endpoint == input.endpoint)
            })
            .collect();
        for &input in selected
            .iter()
            .filter(|input| input.endpoint.direction == Direction::Input)
        {
            let mut output = input.clone();
            output.endpoint.direction = Direction::Output;
            if selected.contains(&output) {
                let (before, after) = scopes
                    .display_pair(input, &output)
                    .map_or((None, None), |(before, after)| (Some(before), Some(after)));
                panes.paired.insert(input.clone(), before);
                panes.paired.insert(output, after);
            }
        }
    }

    pub(super) fn extension_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        notes: &[u8],
        range: Option<(u8, u8)>,
    ) {
        let mut frame = Frame {
            active_notes: notes,
            range,
            language: crate::i18n::language(),
            audio: None,
        };
        if !self.extensions.uses_audio(name) {
            self.extensions.show(name, ui, &frame);
            return;
        }
        let panes = &mut self.scope_panes;
        let key = (name.to_owned(), id.map(str::to_owned));
        let previous = panes.selected_index(&key);
        let selected = Cell::new(previous);
        let display = previous.and_then(|_| {
            let input = panes.selections.get(&key)?;
            if let Some(display) = panes.paired.get(input) {
                return display.clone();
            }
            self.control.as_mut()?.graph_scopes()?.display(input)
        });
        frame.audio = Some(AudioPane {
            sources: &panes.sources,
            selected: &selected,
            waveform: display.as_ref().map(|frame| Waveform {
                first_sample: frame.first_sample,
                samples: &frame.samples,
                shift_samples: frame.shift_samples,
            }),
        });
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        if selected.get() != previous {
            if let Some(source) = selected.get().and_then(|index| panes.sources.get(index)) {
                panes.selections.insert(
                    key,
                    ScopeInput {
                        endpoint: source.endpoint.clone(),
                        midi_node_id: None,
                    },
                );
            } else {
                panes.selections.remove(&key);
            }
        }
    }

    pub(super) fn sync_scope_panes(&mut self, layout: &Layout) {
        let panes = &mut self.scope_panes;
        if !panes.selections.is_empty() {
            let instances = layout.extension_instances();
            panes
                .selections
                .retain(|(name, id), _| instances.contains(&(name.as_str(), id.as_deref())));
        }
        let Some(scopes) = self
            .control
            .as_mut()
            .and_then(crate::control::Control::graph_scopes)
        else {
            return;
        };
        let targets = panes
            .selections
            .values()
            .filter(|input| {
                panes
                    .sources
                    .iter()
                    .any(|source| source.endpoint == input.endpoint)
            })
            .collect();
        match scopes.sync(targets) {
            Ok(()) => panes.error = None,
            Err(error) if panes.error.as_ref() != Some(&error) => {
                panes.error = Some(error.clone());
                self.error(crate::i18n::t("pane_scope"), error);
            }
            Err(_) => {}
        }
    }
}
