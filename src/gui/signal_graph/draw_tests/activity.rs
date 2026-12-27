use super::{Extensions, context, frame};
use eframe::egui::{Color32, Shape};
use repl_extension_api::{Frame, signal_graph::Graph};
use serde_json::json;

#[test]
fn signal_graph_animates_only_measured_wires() {
    use repl_extension_api::signal_graph::{Endpoint, EventActivity, Port};

    let mut graph: Graph = serde_json::from_value(json!({
        "tracks": [{
            "index": 0,
            "nodes": [{"id":"synth", "name":"Synth", "bypassed":false}],
            "inputs":1, "outputs":2, "muted":false, "solo":false,
            "edges":[
                {"event":true, "source":{"kind":"input", "bus":0}, "target":{"kind":"node", "id":"synth", "bus":0}},
                {"event":false, "source":{"kind":"node", "id":"synth", "bus":0}, "target":{"kind":"output", "bus":0}},
                {"event":false, "source":{"kind":"node", "id":"synth", "bus":1}, "target":{"kind":"output", "bus":1}}
            ]
        }],
        "master":null,
        "routes":[
            {"track":0, "source":0, "target":0, "master":false},
            {"track":0, "source":1, "target":1, "master":false}
        ]
    })).unwrap();
    let ctx = context();
    let pulse = if ctx.style_of(ctx.theme()).visuals.dark_mode {
        Color32::from_rgb(230, 180, 255)
    } else {
        Color32::from_rgb(132, 44, 196)
    };
    let mut extensions = Extensions::default();
    let mut draw = |time, graph: &Graph| {
        let data = Frame {
            step_sequencer: None,
            pattern_song: None,
            pattern_sequencer: None,
            active_notes: &[],
            range: None,
            language: "en",
            audio: None,
            clips: None,
            tracks: None,
            signal_graph: Some(graph),
            voicevox: None,
            buffers: None,
            audio_comparison: None,
        };
        frame(&ctx, time, vec![], |ui| {
            extensions.show(crate::extension::SIGNAL_GRAPH, ui, &data)
        })
    };
    let dots = |shapes: Vec<Shape>, level| {
        shapes
            .into_iter()
            .filter_map(|shape| match shape {
                Shape::Circle(circle) if circle.fill == pulse.gamma_multiply(level) => {
                    Some(circle.center)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(dots(draw(0.0, &graph), 1.0).is_empty());
    let track = &mut graph.tracks[0];
    let edge = track.edges.as_ref().unwrap()[0].clone();
    track.activity.events.insert(
        edge.clone(),
        EventActivity {
            strength: 1.0,
            progress: 0.0,
        },
    );
    let start = dots(draw(0.01, &graph), 1.0);
    assert_eq!(start.len(), 1);
    graph.tracks[0].activity.events.insert(
        edge,
        EventActivity {
            strength: 0.5,
            progress: 0.5,
        },
    );
    let middle = dots(draw(0.1, &graph), 0.5);
    assert_eq!(middle.len(), 1);
    assert!(middle[0].x > start[0].x);
    graph.tracks[0].activity.events.clear();
    let audio = &mut graph.tracks[0].activity.audio;
    audio.insert(
        Port {
            node: Endpoint::Node { id: "synth".into() },
            bus: 0,
        },
        0.8,
    );
    audio.insert(
        Port {
            node: Endpoint::Output,
            bus: 0,
        },
        0.8,
    );
    graph.mix_activity.insert(0, 0.5);
    let playing = draw(0.11, &graph);
    assert_eq!(dots(playing.clone(), 0.8).len(), 2);
    assert_eq!(dots(playing, 0.5).len(), 1);
    graph.tracks[0].muted = true;
    graph.mix_activity.clear();
    let muted = draw(0.12, &graph);
    assert_eq!(dots(muted.clone(), 0.8).len(), 1);
    assert!(dots(muted, 0.5).is_empty());
}
