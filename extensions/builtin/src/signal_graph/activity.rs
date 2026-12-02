use super::layout::{Canvas, Lane};
use repl_extension_api::signal_graph::{Edge, Endpoint, Graph, Port};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Activity {
    pub lanes: Vec<LaneActivity>,
    pub routes: Vec<f32>,
    pub device_edges: Vec<f32>,
    pub mix: f32,
    pub device: f32,
}

pub(super) struct LaneActivity {
    nodes: BTreeMap<Endpoint, f32>,
    pub edges: Vec<f32>,
}

impl LaneActivity {
    fn new(lane: &Lane<'_>) -> Self {
        let mut nodes = BTreeMap::new();
        let edges = lane
            .edges
            .iter()
            .map(|edge| {
                let strength = edge_strength(lane, edge);
                if strength > 0.0 {
                    for port in [&edge.source, &edge.target] {
                        raise(&mut nodes, &port.node, strength);
                    }
                }
                strength
            })
            .collect();
        for (port, &strength) in &lane.activity.audio {
            raise(&mut nodes, &port.node, strength);
        }
        Self { nodes, edges }
    }

    pub fn node(&self, node: &Endpoint) -> f32 {
        self.nodes.get(node).copied().unwrap_or_default()
    }
}

fn edge_strength(lane: &Lane<'_>, edge: &Edge) -> f32 {
    if edge.event {
        lane.activity
            .events
            .get(edge)
            .map_or(0.0, |pulse| pulse.strength)
    } else {
        lane.activity
            .audio
            .get(&edge.source)
            .copied()
            .unwrap_or_default()
    }
}

fn output(lane: &Lane<'_>, bus: u32) -> f32 {
    lane.activity
        .audio
        .get(&Port {
            node: Endpoint::Output,
            bus,
        })
        .copied()
        .unwrap_or_default()
}

fn raise(nodes: &mut BTreeMap<Endpoint, f32>, node: &Endpoint, strength: f32) {
    let level = nodes.entry(node.clone()).or_default();
    *level = level.max(strength);
}

impl Activity {
    pub fn new(
        lanes: &[Lane<'_>],
        master: Option<&Lane<'_>>,
        graph: &Graph,
        canvas: &Canvas,
    ) -> Self {
        let tracks: BTreeMap<_, _> = lanes.iter().map(|lane| (lane.index, lane)).collect();
        let mut activity = Self {
            lanes: lanes.iter().chain(master).map(LaneActivity::new).collect(),
            ..Default::default()
        };
        for route in &graph.routes {
            let strength = tracks
                .get(&route.track)
                .filter(|lane| !lane.muted && (!canvas.any_solo || lane.solo))
                .map_or(0.0, |lane| output(lane, route.source));
            activity.routes.push(strength);
            if !route.master {
                activity.mix = activity.mix.max(strength);
            }
        }
        for edge in &canvas.device_edges {
            let bus = edge.source_bus;
            let strength = master.map_or_else(
                || graph.mix_activity.get(&bus).copied().unwrap_or_default(),
                |master| output(master, bus),
            );
            activity.device_edges.push(strength);
            activity.device = activity.device.max(strength);
        }
        activity
    }
}
