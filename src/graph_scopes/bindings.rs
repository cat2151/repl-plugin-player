use super::*;
use repl_extension_api::audio::Direction;
use std::{collections::HashSet, ffi::CString};

struct Request {
    track: CString,
    node: Option<CString>,
    midi: Option<CString>,
    bus: u32,
    input: bool,
    producer: *const Producer,
}

impl Request {
    fn new(
        endpoint: &Endpoint,
        midi: Option<&str>,
        producer: &Arc<Producer>,
    ) -> Result<Self, String> {
        let c_string = |value: &str| CString::new(value).map_err(|error| error.to_string());
        Ok(Self {
            track: c_string(&endpoint.track_id)?,
            node: endpoint.node_id.as_deref().map(c_string).transpose()?,
            midi: midi.map(c_string).transpose()?,
            bus: endpoint.bus,
            input: endpoint.direction == Direction::Input,
            producer: Arc::as_ptr(producer),
        })
    }

    fn binding(&self) -> Binding {
        Binding {
            track_id: self.track.as_ptr(),
            node_id: self
                .node
                .as_ref()
                .map_or(std::ptr::null(), |id| id.as_ptr()),
            midi_node_id: self
                .midi
                .as_ref()
                .map_or(std::ptr::null(), |id| id.as_ptr()),
            bus: self.bus,
            input: u32::from(self.input),
            activity: 0,
            capture: self.producer,
        }
    }
}

impl GraphScopes {
    pub fn sync(
        &mut self,
        targets: HashSet<&Input>,
        pairs: HashSet<Pair>,
        graph: Option<&repl_extension_api::signal_graph::Graph>,
    ) -> Result<(), String> {
        let activity = self.activity.updated(graph);
        if targets.len() == self.subscriptions.len()
            && activity.is_none()
            && targets
                .iter()
                .all(|target| self.subscriptions.contains_key(*target))
            && pairs.len() == self.comparisons.len()
            && pairs.iter().all(|pair| self.comparisons.contains_key(pair))
        {
            return Ok(());
        }
        let mut added = HashMap::new();
        let mut midi_sources = HashMap::new();
        let mut requests = Vec::with_capacity(targets.len());
        for &target in &targets {
            let midi = target.midi_node_id.as_ref().map(|node| {
                let key = (target.endpoint.track_id.clone(), node.clone());
                Arc::clone(midi_sources.entry(key.clone()).or_insert_with(|| {
                    self.midi_sources
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| Arc::new(MidiSource::new()))
                }))
            });
            let subscription = if let Some(subscription) = self.subscriptions.get(target) {
                subscription
            } else {
                let (capture, scope) = scope::Scope::start_graph(self.sample_rate)?;
                added.entry(target.clone()).or_insert(Subscription {
                    producer: Arc::new(Producer::Scope(UnsafeCell::new(ProducerState {
                        capture,
                        block: midi.map(|midi| Block {
                            audio_at: None,
                            audio: Vec::with_capacity(CAPACITY),
                            midi,
                        }),
                    }))),
                    scope,
                })
            };
            requests.push(Request::new(
                &target.endpoint,
                target.midi_node_id.as_deref(),
                &subscription.producer,
            )?);
        }
        let mut new_pairs = HashMap::new();
        for pair in &pairs {
            let subscription = if let Some(subscription) = self.comparisons.get(pair) {
                subscription
            } else {
                new_pairs
                    .entry(pair.clone())
                    .or_insert(comparison::Subscription::start(self.sample_rate)?)
            };
            for (endpoint, producer) in pair.0.iter().zip(&subscription.producers) {
                requests.push(Request::new(endpoint, None, producer)?);
            }
        }
        let mut bindings: Vec<_> = requests.iter().map(Request::binding).collect();
        bindings.extend(activity.as_ref().unwrap_or(&self.activity).bindings());
        // The native snapshots retain their own references before returning.
        let callbacks = Callbacks {
            record,
            midi,
            activity_audio: activity::audio,
            activity_events: activity::events,
            finish,
            retain,
            release,
        };
        if !unsafe { (self.bind)(bindings.as_ptr(), bindings.len(), &callbacks) } {
            return Err("Could not bind graph observation points".into());
        }
        self.subscriptions
            .retain(|target, _| targets.contains(target));
        self.subscriptions.extend(added);
        self.comparisons.retain(|pair, _| pairs.contains(pair));
        self.comparisons.extend(new_pairs);
        self.midi_sources = midi_sources;
        if let Some(activity) = activity {
            activity.mark_registered(graph);
            self.activity = activity;
        }
        Ok(())
    }
}
