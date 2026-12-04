//! Read-only topology captured on the UAPMD control thread.
use crate::{
    audio::{self, ComparisonFrame, LissajousFrame, SpectrogramFrame, SpectrumFeed, WaveformFrame},
    clips::{Note, NoteFlow},
};
use serde::Deserialize;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

#[derive(Deserialize)]
pub struct Graph {
    pub tracks: Vec<Track>,
    pub master: Option<Track>,
    pub routes: Vec<Route>,
    pub device: Option<Device>,
    #[serde(default)]
    pub project_loads: u64,
    #[serde(skip)]
    pub mix_activity: BTreeMap<u32, f32>,
    #[serde(skip)]
    pub activity_registration: Cell<u64>,
    #[serde(skip)]
    pub clicked_plugin: Cell<Option<i32>>,
    #[serde(skip)]
    pub clicked_plugin_ui: Cell<Option<i32>>,
    #[serde(skip)]
    pub clicked_track_volume: Cell<Option<usize>>,
    #[serde(skip)]
    pub clicked_track_input: Cell<Option<usize>>,
    #[serde(skip)]
    pub clicked_effect_bypass: Cell<Option<i32>>,
    #[serde(skip)]
    pub clicked_effect_diff: Cell<Option<i32>>,
    /// The visualizers to preview at their selected audio ports.
    #[serde(skip)]
    pub audio_observations: HashMap<audio::Endpoint, Vec<AudioObservation>>,
    #[serde(skip)]
    pub note_tracks: HashSet<String>,
    #[serde(skip)]
    pub input_singers: HashMap<String, String>,
    /// The tooltip that was drawn this frame. The host consumes this after drawing.
    #[serde(skip)]
    pub preview_request: Cell<Option<PreviewTarget>>,
    #[serde(skip)]
    pub audio_preview: Option<(audio::Endpoint, [AudioObservation; 4])>,
    #[serde(skip)]
    pub note_preview: Option<(String, NoteFlow<Vec<Note>>)>,
    #[serde(skip)]
    pub effect_preview: Option<(i32, Arc<ComparisonFrame>)>,
}

pub enum PreviewTarget {
    Audio(audio::Endpoint),
    Notes(String),
    EffectComparison(i32),
}

pub enum AudioObservation {
    Spectrum(SpectrumFeed),
    Spectrogram(Option<Arc<SpectrogramFrame>>),
    Oscilloscope(Option<Arc<WaveformFrame>>),
    Lissajous(Option<Arc<LissajousFrame>>),
}

#[derive(Deserialize)]
pub struct Device {
    pub name: String,
    pub sample_rate: f64,
    pub channels: u32,
}

#[derive(Deserialize)]
pub struct Track {
    #[serde(skip)]
    pub activity: TrackActivity,
    #[serde(default)]
    pub index: usize,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub clips: Vec<Clip>,
    pub nodes: Vec<Node>,
    pub inputs: u32,
    pub outputs: u32,
    pub muted: bool,
    pub solo: bool,
    pub edges: Option<Vec<Edge>>,
    pub linear: Option<Vec<String>>,
}

#[derive(Default)]
pub struct TrackActivity {
    pub audio: BTreeMap<Port, f32>,
    pub events: BTreeMap<Edge, EventActivity>,
}

pub struct EventActivity {
    pub strength: f32,
    pub progress: f32,
}

#[derive(Deserialize)]
pub struct Clip {
    pub kind: ClipKind,
    pub name: String,
    pub muted: bool,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ClipKind {
    Audio,
    Midi,
}

#[derive(Deserialize)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub plugin_format: Option<String>,
    pub plugin_id: Option<String>,
    pub instance_id: Option<i32>,
    pub effect: Option<bool>,
    pub patch_name: Option<String>,
    pub patch_path: Option<String>,
    pub patch_value: Option<String>,
    #[serde(default)]
    pub patch_details: Vec<String>,
    pub bypassed: bool,
    pub inputs: Option<Vec<u32>>,
    pub outputs: Option<Vec<u32>>,
    #[serde(default)]
    pub event_input: bool,
}

impl Node {
    pub fn is_effect(&self) -> bool {
        self.effect.unwrap_or_else(|| {
            !self.event_input
                && self
                    .inputs
                    .as_ref()
                    .is_some_and(|inputs| !inputs.is_empty())
        })
    }
}

#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
pub struct Edge {
    pub id: Option<i64>,
    pub event: bool,
    pub source: Port,
    pub target: Port,
}

#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
pub struct Port {
    #[serde(flatten)]
    pub node: Endpoint,
    pub bus: u32,
}

#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Endpoint {
    Input,
    Output,
    Node { id: String },
}

#[derive(Deserialize)]
pub struct Route {
    pub track: usize,
    pub source: u32,
    pub target: u32,
    pub master: bool,
}

pub const TRACK_GAIN: &str = "builtin:track_gain";

pub fn display_edges(track: &Track) -> Vec<Edge> {
    if let Some(edges) = &track.edges {
        let mut edges = edges.clone();
        let gain = node(TRACK_GAIN);
        if track.nodes.iter().any(|node| node.id == TRACK_GAIN)
            && !edges
                .iter()
                .any(|edge| edge.source.node == gain || edge.target.node == gain)
        {
            // The full DAG applies the track fader implicitly after the authored graph.
            let mut buses = BTreeSet::new();
            for edge in &mut edges {
                if !edge.event && edge.target.node == Endpoint::Output {
                    buses.insert(edge.target.bus);
                    edge.target.node = gain.clone();
                }
            }
            edges.extend(
                buses
                    .into_iter()
                    .map(|bus| audio(&gain, &Endpoint::Output, bus)),
            );
        }
        return edges;
    }
    let Some(order) = &track.linear else {
        return Vec::new();
    };
    let mut edges = Vec::new();
    let mut previous = Endpoint::Input;
    let mut outputs: Vec<_> = (0..track.inputs).collect();
    for id in order {
        let Some(info) = track.nodes.iter().find(|node| node.id == *id) else {
            continue;
        };
        let current = node(id);
        // In a simple chain each plugin reads the track's event input.
        if info.event_input && !info.bypassed {
            let mut edge = audio(&Endpoint::Input, &current, 0);
            edge.event = true;
            edges.push(edge);
        }
        for &bus in &outputs {
            if info.bypassed
                || info
                    .inputs
                    .as_ref()
                    .is_none_or(|inputs| inputs.contains(&bus))
            {
                edges.push(audio(&previous, &current, bus));
            }
        }
        if !info.bypassed {
            outputs = info
                .outputs
                .clone()
                .unwrap_or_else(|| (0..track.outputs).collect());
        }
        previous = current;
    }
    edges.extend(
        outputs
            .into_iter()
            .filter(|bus| *bus < track.outputs)
            .map(|bus| audio(&previous, &Endpoint::Output, bus)),
    );
    edges
}

fn node(id: &str) -> Endpoint {
    Endpoint::Node { id: id.into() }
}

fn audio(source: &Endpoint, target: &Endpoint, bus: u32) -> Edge {
    Edge {
        event: false,
        id: None,
        source: Port {
            node: source.clone(),
            bus,
        },
        target: Port {
            node: target.clone(),
            bus,
        },
    }
}
