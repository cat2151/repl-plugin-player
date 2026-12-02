use super::{Binding, Producer};
use repl_extension_api::signal_graph::{
    display_edges, Edge, Endpoint, Graph, Port, Track, TrackActivity,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::CString,
    ptr,
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Arc,
    },
    time::Instant,
};

mod capture;
pub(super) use capture::{audio, events, Capture};

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
enum Lane {
    Track(String),
    Master,
    Mix,
}

#[derive(Default, Eq, PartialEq)]
struct Plan {
    audio: BTreeSet<Port>,
    events: BTreeMap<Edge, Option<SerialEvent>>,
}

#[derive(Eq, PartialEq)]
enum SerialEvent {
    Input(i32),
    Output(i32),
}

impl Plan {
    fn for_track(track: &Track) -> Self {
        let mut plan = Self::default();
        for edge in display_edges(track) {
            if edge.event {
                let serial = (edge.source.bus == 0 && edge.target.bus == 0)
                    .then(|| serial_event(track, &edge))
                    .flatten();
                plan.events.insert(edge, serial);
            } else {
                plan.audio.insert(edge.source);
            }
        }
        plan
    }

    fn output(&mut self, bus: u32) {
        self.audio.insert(Port {
            node: Endpoint::Output,
            bus,
        });
    }
}

fn serial_event(track: &Track, edge: &Edge) -> Option<SerialEvent> {
    let instance = |id: &str| {
        track
            .nodes
            .iter()
            .find(|node| node.id == id && !node.bypassed)
            .and_then(|node| node.instance_id)
    };
    match (&edge.source.node, &edge.target.node) {
        (Endpoint::Input, Endpoint::Node { id }) => instance(id).map(SerialEvent::Input),
        (Endpoint::Node { id }, Endpoint::Output) => instance(id).map(SerialEvent::Output),
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct Subscriptions {
    project: Option<u64>,
    registration: u64,
    lanes: BTreeMap<Lane, Subscription>,
    last_read: Option<Instant>,
}

struct Subscription {
    id: CString,
    plan: Plan,
    producer: Arc<Producer>,
}

fn plans(graph: &Graph) -> BTreeMap<Lane, Plan> {
    let mut lanes = BTreeMap::new();
    let mut tracks = HashMap::new();
    for track in &graph.tracks {
        if track.id.is_empty() {
            continue;
        }
        let lane = Lane::Track(track.id.clone());
        tracks.insert(track.index, lane.clone());
        lanes.insert(lane, Plan::for_track(track));
    }
    let mut mix = Plan::default();
    for route in &graph.routes {
        if let Some(plan) = tracks
            .get(&route.track)
            .and_then(|lane| lanes.get_mut(lane))
        {
            plan.output(route.source);
        }
        if !route.master && graph.master.is_none() {
            mix.output(route.target);
        }
    }
    if !mix.audio.is_empty() {
        lanes.insert(Lane::Mix, mix);
    }
    if let Some(master) = &graph.master {
        let mut plan = Plan::for_track(master);
        let mut buses: BTreeSet<_> = (0..master.outputs).collect();
        buses.extend(display_edges(master).into_iter().filter_map(|edge| {
            (!edge.event && edge.target.node == Endpoint::Output).then_some(edge.target.bus)
        }));
        for bus in buses {
            plan.output(bus);
        }
        lanes.insert(Lane::Master, plan);
    }
    lanes.retain(|_, plan| !plan.audio.is_empty() || !plan.events.is_empty());
    lanes
}

impl Subscriptions {
    pub fn updated(&self, graph: Option<&Graph>) -> Option<Self> {
        let project = graph.map(|graph| graph.project_loads);
        if graph.is_some_and(|graph| {
            self.registration != 0 && graph.activity_registration.get() == self.registration
        }) || (graph.is_none() && self.project.is_none())
        {
            return None;
        }
        let plans = graph.map(plans).unwrap_or_default();
        let same_project = self.project == project;
        let existing = |lane: &Lane, plan: &Plan| {
            same_project
                .then(|| self.lanes.get(lane))
                .flatten()
                .filter(|s| s.plan == *plan)
        };
        if same_project
            && plans.len() == self.lanes.len()
            && plans
                .iter()
                .all(|(lane, plan)| existing(lane, plan).is_some())
        {
            self.mark_registered(graph);
            return None;
        }
        let lanes = plans
            .into_iter()
            .filter_map(|(lane, plan)| {
                let id = CString::new(match &lane {
                    Lane::Track(id) => id.as_str(),
                    _ => "",
                })
                .ok()?;
                let producer = existing(&lane, &plan)
                    .map(|subscription| Arc::clone(&subscription.producer))
                    .unwrap_or_else(|| Arc::new(Producer::Activity(Capture::new(&plan))));
                Some((lane, Subscription { id, plan, producer }))
            })
            .collect();
        Some(Self {
            project,
            registration: {
                static NEXT_REGISTRATION: AtomicU64 = AtomicU64::new(1);
                NEXT_REGISTRATION.fetch_add(1, Relaxed)
            },
            lanes,
            last_read: self.last_read,
        })
    }

    pub fn mark_registered(&self, graph: Option<&Graph>) {
        if let Some(graph) = graph {
            graph.activity_registration.set(self.registration);
        }
    }

    pub fn bindings(&self) -> impl Iterator<Item = Binding> + '_ {
        self.lanes.iter().map(|(lane, subscription)| Binding {
            track_id: subscription.id.as_ptr(),
            node_id: ptr::null(),
            midi_node_id: ptr::null(),
            bus: 0,
            input: 0,
            activity: match lane {
                Lane::Track(_) => 1,
                Lane::Master => 2,
                Lane::Mix => 3,
            },
            capture: Arc::as_ptr(&subscription.producer),
        })
    }

    pub fn read(&mut self, graph: &mut Graph) {
        let now = Instant::now();
        let elapsed = self
            .last_read
            .replace(now)
            .map_or(0.0, |last| (now - last).as_secs_f32());
        let read = |lane: Lane, activity: &mut TrackActivity| {
            activity.audio.clear();
            activity.events.clear();
            if let Some(subscription) = self
                .lanes
                .get(&lane)
                .filter(|_| self.project == Some(graph.project_loads))
            {
                if let Producer::Activity(capture) = subscription.producer.as_ref() {
                    capture.read(activity, now, elapsed);
                }
            }
        };
        for track in &mut graph.tracks {
            read(Lane::Track(track.id.clone()), &mut track.activity);
        }
        if let Some(master) = &mut graph.master {
            read(Lane::Master, &mut master.activity);
        }
        let mut mix = TrackActivity::default();
        read(Lane::Mix, &mut mix);
        graph.mix_activity = mix
            .audio
            .into_iter()
            .map(|(port, strength)| (port.bus, strength))
            .collect();
    }
}
