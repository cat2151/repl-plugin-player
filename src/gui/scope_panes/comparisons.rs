use super::{Editor, Layout, PaneKey};
use crate::{
    control::Control,
    extension::{EFFECT_COMPARISONS, EFFECT_DIFF_INSTANCE},
    graph_scopes::Pair,
};
use eframe::egui;
use repl_extension_api::{
    Frame,
    audio::{AudioComparison, Direction, Endpoint, Source},
    signal_graph::{Graph, Node, Track},
};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
};

#[derive(Default)]
pub(super) struct Comparisons {
    sources: Vec<Source>,
    selections: HashMap<PaneKey, [Option<Endpoint>; 2]>,
}

impl Comparisons {
    pub fn update_sources(&mut self, normal: &[Source], graph: Option<&Graph>) {
        self.sources.clear();
        self.sources.extend(normal.iter().map(|source| Source {
            endpoint: source.endpoint.clone(),
            label: source.label.clone(),
        }));
        let mut listed: HashSet<_> = normal
            .iter()
            .map(|source| source.endpoint.clone())
            .collect();
        let Some(graph) = graph else { return };
        for (track, label) in graph
            .tracks
            .iter()
            .filter(|track| !track.id.is_empty())
            .map(|track| (track, format!("Track {}", track.index)))
            .chain(graph.master.iter().map(|track| (track, "Master".into())))
        {
            for node in track.nodes.iter().filter(|node| node.instance_id.is_some()) {
                for direction in [Direction::Input, Direction::Output] {
                    let side = crate::i18n::t(match direction {
                        Direction::Input => "scope_node_input",
                        Direction::Output => "scope_node_output",
                    });
                    for &bus in buses(node, direction) {
                        let endpoint = endpoint(track, node, direction, bus);
                        if listed.insert(endpoint.clone()) {
                            self.sources.push(Source {
                                endpoint,
                                label: format!("{label} · {} · {side} {bus}", node.name),
                            });
                        }
                    }
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.selections.clear();
    }

    fn selection(&self, key: &PaneKey) -> [Option<usize>; 2] {
        self.selections.get(key).map_or([None; 2], |endpoints| {
            endpoints.each_ref().map(|endpoint| {
                self.sources
                    .iter()
                    .position(|source| Some(&source.endpoint) == endpoint.as_ref())
            })
        })
    }

    fn pair(&self, indices: [Option<usize>; 2]) -> Option<Pair> {
        let [Some(pre), Some(post)] = indices else {
            return None;
        };
        Some(Pair([
            self.sources[pre].endpoint.clone(),
            self.sources[post].endpoint.clone(),
        ]))
    }

    pub fn sync(&mut self, instances: &HashSet<(&str, Option<&str>)>) -> HashSet<Pair> {
        self.selections
            .retain(|(view, id), _| instances.contains(&(view.as_str(), id.as_deref())));
        self.selections
            .keys()
            .filter_map(|key| self.pair(self.selection(key)))
            .collect()
    }
}

impl Editor {
    pub(in crate::gui) fn apply_comparison_input(
        &mut self,
        view: String,
        instance: String,
        endpoints: [Endpoint; 2],
    ) {
        self.scope_panes
            .comparisons
            .selections
            .insert((view, Some(instance)), endpoints.map(Some));
    }

    pub(in crate::gui) fn open_effect_comparisons(&mut self, layout: &mut Layout) {
        let Some(graph) = self.signal_graph.as_ref() else {
            return;
        };
        let Some(instance) = graph.clicked_effect_diff.take() else {
            return;
        };
        let Some(selected) = effect_endpoints(graph, instance) else {
            return;
        };
        for view in EFFECT_COMPARISONS {
            self.scope_panes.comparisons.selections.insert(
                (view.into(), Some(EFFECT_DIFF_INSTANCE.into())),
                selected.clone(),
            );
        }
        layout.open_effect_comparisons();
    }

    pub(in crate::gui) fn audio_comparison_pane(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        id: Option<&str>,
        frame: Frame<'_>,
    ) {
        let comparisons = &mut self.scope_panes.comparisons;
        let key = (name.to_owned(), id.map(str::to_owned));
        let previous = comparisons.selection(&key);
        let selected = Cell::new(previous);
        let comparison_frame = comparisons.pair(previous).and_then(|pair| {
            self.control
                .as_mut()
                .and_then(Control::graph_scopes)?
                .comparison(&pair)
        });
        let frame = Frame {
            step_sequencer: None,
            pattern_song: None,
            pattern_sequencer: None,
            audio_comparison: Some(AudioComparison {
                sources: &comparisons.sources,
                selected: &selected,
                frame: comparison_frame.as_deref(),
            }),
            ..frame
        };
        ui.push_id((name, id), |ui| self.extensions.show(name, ui, &frame));
        let next = selected.get();
        if next != previous {
            comparisons.selections.insert(
                key,
                next.map(|index| {
                    index
                        .and_then(|index| comparisons.sources.get(index))
                        .map(|source| source.endpoint.clone())
                }),
            );
        }
    }
}

fn buses(node: &Node, direction: Direction) -> &[u32] {
    match direction {
        Direction::Input => &node.inputs,
        Direction::Output => &node.outputs,
    }
    .as_deref()
    .unwrap_or_default()
}

fn endpoint(track: &Track, node: &Node, direction: Direction, bus: u32) -> Endpoint {
    Endpoint {
        track_id: track.id.clone(),
        node_id: Some(node.id.clone()),
        direction,
        bus,
    }
}

pub(super) fn effect_endpoints(graph: &Graph, instance: i32) -> Option<[Option<Endpoint>; 2]> {
    let (_, track, node) = super::super::signal_graph::find_node(graph, instance)?;
    let inputs = buses(node, Direction::Input);
    let outputs = buses(node, Direction::Output);
    let common = inputs
        .iter()
        .copied()
        .filter(|bus| outputs.contains(bus))
        .min();
    Some([Direction::Input, Direction::Output].map(|direction| {
        let bus = common.or_else(|| buses(node, direction).iter().copied().min())?;
        Some(endpoint(track, node, direction, bus))
    }))
}
