use super::{
    dock::Layout,
    pane_inputs::{PaneKey, Place, Port},
    Editor,
};
use crate::{
    graph_scopes::Input as ScopeInput,
    scope::Display,
    timeline::projection::{array, View},
};
use eframe::egui;
use repl_extension_api::{
    audio::{AudioPane, Direction, Endpoint, Lissajous, Source, Spectrogram, Spectrum, Waveform},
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
    /// Where each of `sources` is in the project.
    places: Vec<Place>,
    /// The track ids in project order.
    pub track_ids: Vec<String>,
    pub(super) selections: HashMap<PaneKey, ScopeInput>,
    /// Where each pane's input was last seen. A pane whose input's IDs are gone, as after
    /// a restart, takes the source at that place once one is there.
    pub saved: HashMap<PaneKey, Place>,
    paired: HashMap<ScopeInput, Option<Arc<Display>>>,
    /// The plugin that receives each track's MIDI, by track id. A source chosen in a pane's
    /// list reads its notes there, so the window follows the pitch being played.
    midi_nodes: HashMap<String, String>,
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
        self.places.clear();
        self.track_ids.clear();
        let previous = std::mem::take(&mut self.midi_nodes);
        if let Some(snapshot) = snapshot {
            for (index, entry) in array(&snapshot["tracks"]).iter().enumerate() {
                let Some(track_id) = entry["trackId"].as_str() else {
                    continue;
                };
                let label = format!("{track} {index}");
                self.track_ids.push(track_id.into());
                self.places.push(Place {
                    track: index,
                    port: Some(Port {
                        node: None,
                        direction: Direction::Output,
                        bus: 0,
                    }),
                });
                self.sources.push(Source {
                    label: label.clone(),
                    endpoint: Endpoint {
                        track_id: track_id.into(),
                        node_id: None,
                        direction: Direction::Output,
                        bus: 0,
                    },
                });
                self.add_node_sources(entry, index, &label);
                let midi_node = array(&entry["graph"]["connections"])
                    .iter()
                    .find_map(|link| {
                        (link["busType"] == "event" && link["source"]["type"] == "graphInput")
                            .then(|| link["target"]["nodeId"].as_str())
                            .flatten()
                    });
                if let Some(node) = midi_node {
                    self.midi_nodes.insert(track_id.into(), node.into());
                }
            }
        }
        self.follow_replaced_instruments(&previous);
        self.follow_places();
    }

    /// Notes where each found input is, and moves each input whose IDs are gone to the
    /// source now at its saved place.
    pub(super) fn follow_places(&mut self) {
        for (key, input) in &self.selections {
            if let Some(index) = self.position(&input.endpoint) {
                self.saved.insert(key.clone(), self.places[index].clone());
            }
        }
        for (key, place) in &self.saved {
            let found = (self.selections.get(key))
                .is_some_and(|input| self.position(&input.endpoint).is_some());
            let Some(index) = self.places.iter().position(|other| other == place) else {
                continue;
            };
            if !found {
                let endpoint = self.sources[index].endpoint.clone();
                let midi_node_id = self.midi_nodes.get(&endpoint.track_id).cloned();
                let input = ScopeInput {
                    endpoint,
                    midi_node_id,
                };
                self.selections.insert(key.clone(), input);
            }
        }
    }

    fn position(&self, endpoint: &Endpoint) -> Option<usize> {
        self.sources
            .iter()
            .position(|source| &source.endpoint == endpoint)
    }

    /// The name of the source the pane reads, while it is in the project.
    pub fn label(&self, key: &PaneKey) -> Option<&str> {
        let index = self.position(&self.selections.get(key)?.endpoint)?;
        Some(&self.sources[index].label)
    }

    /// The name of the track's output source.
    pub fn track_label(&self, track_id: &str) -> Option<&str> {
        self.sources
            .iter()
            .find(|source| {
                source.endpoint.node_id.is_none() && source.endpoint.track_id == track_id
            })
            .map(|source| &source.label[..])
    }

    /// Moves each pane that reads its notes from a track's MIDI receiver to the plugin that
    /// receives the track's MIDI now, so replacing the instrument keeps the pitch window.
    fn follow_replaced_instruments(&mut self, previous: &HashMap<String, String>) {
        for input in self.selections.values_mut() {
            let track = &input.endpoint.track_id;
            let Some(midi) = input.midi_node_id.as_mut() else {
                continue;
            };
            if previous.get(track) == Some(midi) {
                if let Some(current) = self.midi_nodes.get(track) {
                    midi.clone_from(current);
                }
            }
        }
    }

    fn add_node_sources(&mut self, entry: &Value, track: usize, track_label: &str) {
        let track_id = entry["trackId"].as_str().unwrap_or_default();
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
            let nth = nodes[..index]
                .iter()
                .filter(|other| other["isPlugin"] == true && other["displayName"] == name)
                .count();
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
                    self.places.push(Place {
                        track,
                        port: Some(Port {
                            node: Some((name.into(), nth)),
                            direction,
                            bus,
                        }),
                    });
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

    /// Each pane takes the source at its saved place once one is there.
    pub fn forget_selections(&mut self) {
        self.selections.clear();
    }

    /// A script's choice replaces the saved place until its source is seen.
    pub fn apply_request(&mut self, view: String, instance: String, input: ScopeInput) {
        let key = (view, Some(instance));
        self.saved.remove(&key);
        self.selections.insert(key, input);
    }

    fn selected_index(&self, pane: &PaneKey) -> Option<usize> {
        self.position(&self.selections.get(pane)?.endpoint)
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
        view: Option<&View>,
    ) {
        let mut frame = Frame {
            active_notes: notes,
            range: view.and_then(View::pitch_range),
            language: crate::i18n::language(),
            audio: None,
            clips: None,
            track_pitches: &[],
        };
        if self.extensions.uses_track_pitches(name) {
            let track_pitches =
                super::clip_panes::track_pitches(view, self.timeline_at.elapsed().as_secs_f64());
            frame.track_pitches = &track_pitches;
            ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
            return;
        }
        if self.extensions.uses_clips(name) {
            self.clip_pane(ui, name, id, frame, view);
            return;
        }
        if !self.extensions.uses_audio(name) {
            self.extensions.show(name, ui, &frame);
            return;
        }
        let panes = &mut self.scope_panes;
        let key = (name.to_owned(), id.map(str::to_owned));
        let previous = panes.selected_index(&key);
        let selected = Cell::new(previous);
        let input = previous.and_then(|_| panes.selections.get(&key));
        let scopes = self
            .control
            .as_mut()
            .and_then(crate::control::Control::graph_scopes);
        let display = input.and_then(|input| {
            if let Some(display) = panes.paired.get(input) {
                return display.clone();
            }
            scopes.as_ref()?.display(input)
        });
        let spectrum = input.and_then(|input| scopes.as_ref()?.spectrum(input));
        let lissajous = input.and_then(|input| scopes.as_ref()?.lissajous(input));
        let spectrogram = input.and_then(|input| scopes.as_ref()?.spectrogram(input));
        let columns: Vec<_> = spectrogram
            .iter()
            .flat_map(|frame| &frame.columns)
            .map(|column| column.as_ref().map(|column| &column.bins[..]))
            .collect();
        let pitches = match (view, input) {
            (Some(view), Some(input)) => super::clip_panes::pitches(view, &input.endpoint.track_id),
            _ => Vec::new(),
        };
        frame.audio = Some(AudioPane {
            sources: &panes.sources,
            selected: &selected,
            waveform: display.as_ref().map(|frame| Waveform {
                first_sample: frame.first_sample,
                samples: &frame.samples,
                shift_samples: frame.shift_samples,
            }),
            spectrum: spectrum.as_ref().map(|frame| Spectrum {
                bins: &frame.bins,
                sample_rate: frame.sample_rate,
            }),
            lissajous: lissajous.as_ref().map(|frame| Lissajous {
                samples: &frame.samples,
            }),
            spectrogram: spectrogram.as_ref().map(|frame| Spectrogram {
                columns: &columns,
                newest: frame.newest,
                sample_rate: frame.sample_rate,
            }),
            pitches: &pitches,
        });
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        if selected.get() != previous {
            if let Some(index) = selected.get().filter(|&index| index < panes.sources.len()) {
                let source = &panes.sources[index];
                panes.saved.insert(key.clone(), panes.places[index].clone());
                panes.selections.insert(
                    key,
                    ScopeInput {
                        endpoint: source.endpoint.clone(),
                        midi_node_id: panes.midi_nodes.get(&source.endpoint.track_id).cloned(),
                    },
                );
            } else {
                panes.selections.remove(&key);
                panes.saved.remove(&key);
            }
        }
    }

    pub(super) fn sync_scope_panes(&mut self, layout: &Layout) {
        let panes = &mut self.scope_panes;
        if !panes.selections.is_empty() || !panes.saved.is_empty() {
            let instances = layout.extension_instances();
            let shown = |(name, id): &PaneKey| instances.contains(&(name.as_str(), id.as_deref()));
            panes.selections.retain(|key, _| shown(key));
            panes.saved.retain(|key, _| shown(key));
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
