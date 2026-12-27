use super::{Extensions, context, frame};
use eframe::egui::{self, Color32, Event, Pos2, Shape, TextureId, epaint::ColorMode};
use repl_extension_api::{
    Frame,
    audio::{
        Direction, Endpoint, LissajousFrame, SpectrogramFrame, SpectrumFeed, SpectrumFrame,
        WaveformFrame,
    },
    clips::{Note, NoteFlow},
    signal_graph::{AudioObservation, Graph, PreviewTarget},
};
use serde_json::json;
use std::sync::Arc;

#[test]
fn spectrum_observation_follows_the_audio_port_and_draws_latest_bins_on_hover() {
    let mut graph: Graph = serde_json::from_value(json!({
        "tracks": [{
            "id": "keys", "nodes": [{
                "id":"synth","name":"Synth","bypassed":false,"plugin_id":"test.synth","instance_id":1,
                "inputs":[0],"outputs":[0]
            }],
            "inputs": 1, "outputs": 1, "muted": false, "solo": false,
            "edges": [
                {"event":false,"source":{"kind":"input","bus":0},"target":{"kind":"node","id":"synth","bus":0}},
                {"event":false,"source":{"kind":"node","id":"synth","bus":0},"target":{"kind":"output","bus":0}}
            ]
        }],
        "routes": []
    }))
    .unwrap();
    let ctx = context();
    ctx.all_styles_mut(|style| style.interaction.tooltip_delay = 0.15);
    let color = if ctx.style_of(ctx.theme()).visuals.dark_mode {
        Color32::from_rgb(101, 207, 226)
    } else {
        Color32::from_rgb(0, 105, 131)
    };
    let mut extensions = Extensions::default();
    let mut draw = |graph: &Graph, time, events| {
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
        frame(&ctx, time, events, |ui| {
            extensions.show(crate::extension::SIGNAL_GRAPH, ui, &data);
        })
    };
    let branches = |shapes: &[Shape], color| {
        shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::LineSegment { points, stroke }
                    if stroke.color == color
                        && points[0].x != points[1].x
                        && points[0].y > points[1].y =>
                {
                    Some(*points)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let peak = |shapes: &[Shape]| -> Option<Pos2> {
        shapes.iter().find_map(|shape| match shape {
            Shape::Path(path) if path.stroke.color == ColorMode::Solid(Color32::LIGHT_GREEN) => {
                path.points
                    .iter()
                    .copied()
                    .min_by(|a, b| a.y.total_cmp(&b.y))
            }
            _ => None,
        })
    };
    let feed = SpectrumFeed::default();
    let mut input = Endpoint {
        track_id: "keys".into(),
        node_id: None,
        direction: Direction::Output,
        bus: 0,
    };
    let idle = branches(&draw(&graph, 0.0, vec![]), color.gamma_multiply(0.6));
    assert_eq!(idle.len(), 3, "plugin input and output, and track output");
    let [pin, icon] = idle[2];
    assert!(icon.x > pin.x);
    assert!(graph.preview_request.take().is_none());

    assert!(peak(&draw(&graph, 0.1, vec![Event::PointerMoved(icon)])).is_none());
    assert!(graph.preview_request.take().is_none());
    draw(&graph, 0.2, vec![]);
    assert!(graph.preview_request.take().is_none());
    draw(&graph, 0.3, vec![]);
    let empty_preview = draw(&graph, 0.4, vec![]);
    assert!(
        empty_preview
            .iter()
            .any(|shape| matches!(shape, Shape::Text(text) if text.galley.text() == "Spectrum"))
    );
    assert!(peak(&empty_preview).is_none());
    assert!(
        matches!(graph.preview_request.take(), Some(PreviewTarget::Audio(port)) if port == input)
    );
    graph.audio_observations.insert(
        input.clone(),
        vec![AudioObservation::Spectrum(feed.clone())],
    );
    let publish = |bin| {
        let mut bins = vec![[-100.0; 2]; 2049];
        bins[bin] = [-6.0; 2];
        feed.publish(Some(Arc::new(SpectrumFrame {
            bins,
            sample_rate: 48_000,
        })));
    };
    publish(10);
    let shapes = draw(&graph, 0.5, vec![]);
    assert_eq!(branches(&shapes, color), vec![[pin, icon]]);
    let low = peak(&shapes).unwrap();
    publish(100);
    assert!(peak(&draw(&graph, 0.6, vec![])).unwrap().x > low.x);

    graph.audio_observations.remove(&input);
    input.node_id = Some("synth".into());
    input.direction = Direction::Input;
    graph
        .audio_observations
        .insert(input, vec![AudioObservation::Spectrum(feed)]);
    graph.preview_request.take();
    let shapes = draw(&graph, 0.7, vec![Event::PointerGone]);
    let [branch] = branches(&shapes, color).try_into().unwrap();
    let [pin, icon]: [Pos2; 2] = branch;
    assert!(icon.x < pin.x);
    assert!(peak(&shapes).is_none());
    assert!(graph.preview_request.take().is_none());
    graph.audio_observations.clear();
    assert_eq!(
        branches(&draw(&graph, 0.8, vec![]), color.gamma_multiply(0.6)),
        idle
    );
}

#[test]
fn audio_previews_share_a_marker_and_note_flow_uses_the_input_event_port() {
    let mut graph: Graph = serde_json::from_value(json!({
        "tracks": [{
            "id": "keys", "nodes": [], "inputs": 1, "outputs": 1,
            "muted": false, "solo": false, "linear": []
        }],
        "routes": []
    }))
    .unwrap();
    let bins = Arc::new(SpectrumFrame {
        bins: vec![[-30.0; 2]; 5],
        sample_rate: 48_000,
    });
    graph.audio_observations.insert(
        Endpoint {
            track_id: "keys".into(),
            node_id: None,
            direction: Direction::Output,
            bus: 0,
        },
        vec![
            AudioObservation::Spectrum(SpectrumFeed::default()),
            AudioObservation::Spectrogram(Some(Arc::new(SpectrogramFrame {
                columns: vec![None, Some(bins)],
                newest: 2,
                sample_rate: 48_000,
            }))),
            AudioObservation::Oscilloscope(Some(Arc::new(WaveformFrame {
                samples: vec![[0.0; 2], [0.3; 2], [0.0; 2], [-0.3; 2]],
                first_sample: 100,
                note: 60,
                sample_rate: 48_000,
                shift_samples: 0.0,
            }))),
            AudioObservation::Lissajous(Some(Arc::new(LissajousFrame {
                samples: vec![[0.0, 0.3], [0.3, 0.0], [0.0, -0.3]],
            }))),
        ],
    );
    graph.note_tracks.insert("keys".into());
    graph.note_preview = Some((
        "keys".into(),
        NoteFlow {
            notes: vec![Note {
                pitch: 60,
                start: 1.0,
                end: 2.0,
            }],
            playhead: 0.0,
            playing: false,
            repeat: None,
        },
    ));
    let ctx = context();
    let mut extensions = Extensions::default();
    let mut draw = |time, events| {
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
            signal_graph: Some(&graph),
            voicevox: None,
            buffers: None,
            audio_comparison: None,
        };
        frame(&ctx, time, events, |ui| {
            extensions.show(crate::extension::SIGNAL_GRAPH, ui, &data);
        })
    };
    let (audio, event) = if ctx.style_of(ctx.theme()).visuals.dark_mode {
        (
            Color32::from_rgb(101, 207, 226),
            Color32::from_rgb(246, 185, 92),
        )
    } else {
        (
            Color32::from_rgb(0, 105, 131),
            Color32::from_rgb(147, 86, 11),
        )
    };
    let shapes = draw(0.0, vec![]);
    let marker = |color| {
        let branches: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::LineSegment { points, stroke }
                    if stroke.color == color
                        && points[0].x < points[1].x
                        && points[0].y > points[1].y =>
                {
                    Some(*points)
                }
                _ => None,
            })
            .collect();
        let [branch] = <[_; 1]>::try_from(branches).unwrap();
        branch
    };
    let [audio_pin, audio_icon] = marker(audio);
    let [note_pin, note_icon] = marker(event);
    assert!(note_pin.x < audio_pin.x);
    assert!(
        note_pin.y > audio_pin.y,
        "the MIDI port follows the audio port on Input"
    );

    draw(0.1, vec![Event::PointerMoved(audio_icon)]);
    draw(0.2, vec![]);
    let hover = draw(0.3, vec![]);
    for name in ["Spectrum", "Spectrogram", "Oscilloscope", "Lissajous"] {
        assert!(
            hover
                .iter()
                .any(|shape| matches!(shape, Shape::Text(text) if text.galley.text() == name))
        );
    }
    for len in [3, 4] {
        assert!(hover.iter().any(|shape| matches!(
            shape, Shape::Path(path)
                if path.points.len() == len && path.stroke.color == ColorMode::Solid(Color32::LIGHT_GREEN)
        )));
    }
    assert!(hover.iter().any(|shape| matches!(
        shape, Shape::Mesh(mesh) if mesh.texture_id != TextureId::default()
    )));

    draw(0.4, vec![Event::PointerMoved(note_icon)]);
    draw(0.5, vec![]);
    let hover = draw(0.6, vec![]);
    assert!(matches!(
        graph.preview_request.take(),
        Some(PreviewTarget::Notes(track)) if track == "keys"
    ));
    assert!(hover.iter().any(|shape| matches!(
        shape, Shape::Rect(rect) if rect.fill == Color32::from_rgb(0x66, 0xd9, 0xef).gamma_multiply(0.9)
            && rect.corner_radius == egui::CornerRadius::same(2)
    )));
    assert!(
        !hover
            .iter()
            .any(|shape| matches!(shape, Shape::Text(text) if text.galley.text() == "Spectrum"))
    );
}
