use super::topology;
use eframe::egui::{pos2, vec2, Id, Pos2, Rect, Vec2};
use repl_extension_api::signal_graph::{
    display_edges, Clip, Edge, Endpoint, Route, Track, TrackActivity, TRACK_GAIN,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Bound::Excluded,
};

pub const NODE_WIDTH: f32 = 124.0;
const COLUMN: f32 = 164.0;
const PAD: f32 = 10.0;
const HEADER: f32 = 30.0;
type Pin = (bool, bool, u32);

pub struct Node {
    pub rect: Rect,
    pub id: Id,
    pub label: String,
    pub plugin_format: Option<String>,
    pub plugin_id: Option<String>,
    pub plugin_instance: Option<i32>,
    pub effect_instance: Option<i32>,
    pub patch_name: Option<String>,
    pub bypassed: bool,
    pub pins: BTreeSet<Pin>,
    pub details: Vec<String>,
}

impl Node {
    fn new(id: Id, label: String) -> Self {
        Self {
            rect: Rect::NOTHING,
            id,
            label,
            plugin_format: None,
            plugin_id: None,
            plugin_instance: None,
            effect_instance: None,
            patch_name: None,
            bypassed: false,
            pins: BTreeSet::new(),
            details: Vec::new(),
        }
    }

    fn height(&self) -> f32 {
        let ins = self.pins.iter().filter(|pin| !pin.0).count();
        (14.0 + 12.0 * ins.max(self.pins.len() - ins) as f32).max(42.0)
    }

    fn place(&mut self, x: f32, y: f32) {
        self.rect = Rect::from_min_size(pos2(x, y), vec2(NODE_WIDTH, self.height()));
    }

    pub fn pin(&self, output: bool, event: bool, bus: u32) -> Option<Pos2> {
        let y = self
            .pins
            .iter()
            .filter(|pin| pin.0 == output)
            .position(|pin| *pin == (output, event, bus))?;
        Some(pos2(
            if output {
                self.rect.right()
            } else {
                self.rect.left()
            },
            self.rect.top() + 13.0 + 12.0 * y as f32,
        ))
    }
}

pub struct Lane<'a> {
    pub index: usize,
    pub track_id: &'a str,
    pub activity: &'a TrackActivity,
    pub mix_target: Option<usize>,
    pub label: String,
    pub muted: bool,
    pub solo: bool,
    pub rect: Rect,
    pub edges: Vec<Edge>,
    pub detours: Vec<Option<f32>>,
    pub nodes: BTreeMap<Endpoint, Node>,
    pub clips: Option<&'a [Clip]>,
    columns: BTreeMap<Endpoint, usize>,
}

impl<'a> Lane<'a> {
    pub fn new(track: &'a Track, label: String, id: Id, ja: bool) -> Self {
        let edges = display_edges(track);
        let columns = topology::columns(track, &edges);
        let mut input = Node::new(id.with("in"), "Input".into());
        let mut output = Node::new(id.with("out"), "Output".into());
        for bus in 0..track.inputs {
            input.pins.insert((true, false, bus));
        }
        for bus in 0..track.outputs {
            output.pins.insert((false, false, bus));
        }
        let mut nodes = BTreeMap::from([(Endpoint::Input, input), (Endpoint::Output, output)]);
        for info in &track.nodes {
            let label = if info.name.is_empty() {
                &info.id
            } else {
                &info.name
            };
            let mut node = Node::new(id.with(("node", &info.id)), label.clone());
            node.plugin_format = info.plugin_format.clone();
            node.plugin_id = info.plugin_id.clone();
            node.plugin_instance = info.plugin_id.as_ref().and(info.instance_id);
            if info.is_effect() {
                node.effect_instance = node.plugin_instance;
            }
            node.patch_name = info.patch_name.clone();
            node.bypassed = info.bypassed;
            node.details.extend(info.patch_details.iter().cloned());
            if node.bypassed {
                node.details
                    .push(if ja { "バイパス中" } else { "Bypassed" }.into());
            }
            nodes.insert(topology::node(&info.id), node);
        }
        for edge in &edges {
            if let Some(node) = nodes.get_mut(&edge.source.node) {
                node.pins.insert((true, edge.event, edge.source.bus));
            }
            if let Some(node) = nodes.get_mut(&edge.target.node) {
                node.pins.insert((false, edge.event, edge.target.bus));
            }
        }
        Self {
            index: track.index,
            track_id: &track.id,
            activity: &track.activity,
            mix_target: (!track.id.is_empty()).then_some(track.index),
            label,
            muted: track.muted,
            solo: track.solo,
            rect: Rect::NOTHING,
            edges,
            detours: Vec::new(),
            nodes,
            clips: Some(&track.clips),
            columns,
        }
    }

    fn output_column(&self) -> usize {
        self.columns.values().copied().max().unwrap_or(0) + 1
    }

    fn place(&mut self, x: f32, y: f32, output: usize) {
        let width = 2.0 * PAD + output as f32 * COLUMN + NODE_WIDTH;
        let column = |endpoint: &Endpoint| match endpoint {
            Endpoint::Input => Some(0),
            Endpoint::Output => Some(output),
            other => self.columns.get(other).copied(),
        };
        let mut bottoms = BTreeMap::new();
        for (endpoint, node) in &mut self.nodes {
            let index = column(endpoint).unwrap();
            let bottom = bottoms.entry(index).or_insert(y + HEADER);
            node.place(x + PAD + index as f32 * COLUMN, *bottom);
            *bottom = node.rect.bottom() + PAD;
        }
        let mut bottom = bottoms
            .values()
            .copied()
            .reduce(f32::max)
            .unwrap_or(y + HEADER);
        // Keep links that skip an occupied column visible below the nodes.
        self.detours = self
            .edges
            .iter()
            .map(|edge| {
                let from = column(&edge.source.node)?;
                let to = column(&edge.target.node)?;
                if from + 1 >= to
                    || bottoms
                        .range((Excluded(from), Excluded(to)))
                        .next()
                        .is_none()
                {
                    return None;
                }
                let y = bottom;
                bottom += 8.0;
                Some(y)
            })
            .collect();
        self.rect = Rect::from_min_max(pos2(x, y), pos2(x + width, bottom));
    }

    pub fn pin(&self, node: &Endpoint, output: bool, event: bool, bus: u32) -> Option<Pos2> {
        self.nodes.get(node)?.pin(output, event, bus)
    }
}

pub struct Canvas {
    pub size: Vec2,
    pub mix: Option<Node>,
    pub device: Node,
    pub device_edges: Vec<DeviceEdge>,
    pub any_solo: bool,
    route_start: f32,
    route_count: usize,
}

pub struct DeviceEdge {
    pub source_bus: u32,
    pub from: Pos2,
    pub to: Pos2,
}

impl Canvas {
    pub fn place(
        id: Id,
        lanes: &mut [Lane<'_>],
        mut master: Option<&mut Lane<'_>>,
        routes: &[Route],
        ja: bool,
    ) -> Self {
        let mut mix = None;
        let mut device = Node::new(id.with("device"), "Device".into());
        device.pins.insert((false, false, 0));
        let gain = topology::node(TRACK_GAIN);
        if let Some(shared_column) = lanes
            .iter()
            .filter_map(|lane| lane.columns.get(&gain))
            .copied()
            .max()
        {
            for lane in lanes.iter_mut() {
                if let Some(&column) = lane.columns.get(&gain) {
                    // Shift this column and everything to its right together to preserve the flow.
                    for index in lane.columns.values_mut().filter(|index| **index >= column) {
                        *index += shared_column - column;
                    }
                }
            }
        }
        let output = lanes.iter().map(Lane::output_column).max().unwrap_or(1);
        let mut bottom = PAD;
        let mut right = PAD;
        let mut any_solo = false;
        for route in routes {
            if let Some(lane) = lanes.iter_mut().find(|lane| lane.index == route.track) {
                lane.nodes.get_mut(&Endpoint::Output).unwrap().pins.insert((
                    true,
                    false,
                    route.source,
                ));
            }
            let target = if route.master {
                master
                    .as_deref_mut()
                    .and_then(|lane| lane.nodes.get_mut(&Endpoint::Input))
            } else {
                Some(mix.get_or_insert_with(|| {
                    Node::new(
                        id.with("mix"),
                        if ja {
                            "メインミックス"
                        } else {
                            "Main Mix"
                        }
                        .into(),
                    )
                }))
            };
            if let Some(target) = target {
                target.pins.insert((false, false, route.target));
            }
        }
        for lane in lanes.iter_mut() {
            lane.place(PAD, bottom, output);
            bottom = lane.rect.bottom() + PAD;
            right = lane.rect.right();
            any_solo |= lane.solo;
        }
        let route_start = right + PAD;
        let destination = route_start + (routes.len().min(48) * 5) as f32 + 30.0;
        let mut device_edges = Vec::new();
        let mut device_sources = Vec::new();
        let middle = (bottom * 0.5 - 32.0).max(PAD);
        let mut device_y = middle;
        let mut mix_y = middle + HEADER;
        right = destination;
        if let Some(master) = master {
            let node = master.nodes.get_mut(&Endpoint::Output).unwrap();
            let buses: Vec<_> = node
                .pins
                .iter()
                .filter(|pin| !pin.0 && !pin.1)
                .map(|pin| pin.2)
                .collect();
            for &bus in &buses {
                node.pins.insert((true, false, bus));
            }
            master.place(destination - PAD, middle, master.output_column());
            device_sources.extend(buses.into_iter().filter_map(|bus| {
                master
                    .pin(&Endpoint::Output, true, false, bus)
                    .map(|from| (bus, from))
            }));
            device_y = master.nodes[&Endpoint::Output].rect.top();
            mix_y = master.rect.bottom() + PAD;
            bottom = bottom.max(mix_y);
            right = right.max(master.rect.right());
        } else if let Some(mix) = &mut mix {
            // The engine folds the mix context to device output when there is no master.
            let outputs: Vec<_> = mix
                .pins
                .iter()
                .map(|&(_, event, bus)| (true, event, bus))
                .collect();
            mix.pins.extend(outputs);
            device_y = mix_y;
        }
        if let Some(mix) = &mut mix {
            mix.place(destination, mix_y);
            device_sources.extend(mix.pins.iter().filter(|pin| pin.0).filter_map(
                |&(output, event, bus)| mix.pin(output, event, bus).map(|from| (bus, from)),
            ));
            right = right.max(mix.rect.right());
            bottom = bottom.max(mix.rect.bottom() + PAD);
        }
        device.place(right + 42.0, device_y);
        if let Some(to) = device.pin(false, false, 0) {
            device_edges.extend(
                device_sources
                    .into_iter()
                    .map(|(source_bus, from)| DeviceEdge {
                        source_bus,
                        from,
                        to,
                    }),
            );
        }
        Self {
            size: vec2(
                device.rect.right() + PAD,
                bottom.max(device.rect.bottom() + PAD),
            ),
            mix,
            device,
            device_edges,
            any_solo,
            route_start,
            route_count: routes.len(),
        }
    }

    pub fn route_x(&self, index: usize) -> f32 {
        self.route_start + index as f32 * 240.0 / self.route_count.max(48) as f32
    }
}
