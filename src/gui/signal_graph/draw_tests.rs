use crate::extension::Extensions;
use crate::extension::tests::{context, frame};
use eframe::egui::{self, Color32, Event, PointerButton, Rect, Shape, epaint::ColorMode};
use repl_extension_api::{Frame, signal_graph::Graph};
use serde_json::json;

fn lane_bounds(shapes: &[Shape], header: Rect) -> Rect {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.rect.contains(header.center()) => Some(rect.rect),
            _ => None,
        })
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap()
}

mod activity;
mod controls;
mod observation;
mod thumbnail;

#[test]
fn signal_graph_keeps_all_routes_visible_when_lane_headers_are_clicked() {
    let graph: Graph = serde_json::from_value(json!({
        "tracks": [
            {
                "index": 0, "id": "keys", "nodes": [
                    {"id": "s", "name": "Source", "bypassed": false, "inputs": [0],
                     "event_input": true,
                     "plugin_format":"CLAP", "plugin_id":"test.instrument", "instance_id":42},
                    {"id": "a", "name": "Branch A", "bypassed": false, "inputs": [0],
                     "event_input": true, "effect": true,
                     "plugin_format":"CLAP", "plugin_id":"test.effect", "instance_id":43},
                    {"id": "b", "name": "Branch B", "bypassed": false},
                    {"id": "builtin:track_gain", "name": "Track Volume", "bypassed": false}
                ],
                "inputs": 1, "outputs": 2, "muted": false, "solo": false,
                "edges": [
                    {"event": true, "source": {"kind":"input", "bus":0}, "target":{"kind":"node", "id":"s", "bus":0}},
                    {"event": false, "source":{"kind":"node", "id":"s", "bus":0}, "target":{"kind":"node", "id":"a", "bus":0}},
                    {"event": false, "source":{"kind":"node", "id":"s", "bus":0}, "target":{"kind":"node", "id":"b", "bus":0}},
                    {"event": false, "source":{"kind":"node", "id":"a", "bus":0}, "target":{"kind":"output", "bus":0}},
                    {"event": false, "source":{"kind":"node", "id":"b", "bus":0}, "target":{"kind":"output", "bus":1}},
                    {"event": false, "source":{"kind":"node", "id":"s", "bus":0}, "target":{"kind":"output", "bus":1}}
                ]
            },
            {
                "index": 1, "id": "drums", "name": "Drums", "nodes": [
                    {"id": "builtin:track_gain", "name": "Track Volume", "bypassed": false},
                    {"id": "analyser", "name": "Analyser", "bypassed": false}
                ],
                "inputs": 1, "outputs": 1, "muted": true, "solo": true,
                "linear": ["builtin:track_gain", "analyser"]
            }
        ],
        "master": {
            "nodes": [], "inputs": 2, "outputs": 1, "muted": false, "solo": false, "linear": []
        },
        "routes": [
            {"track":0, "source":0, "target":1, "master":true},
            {"track":0, "source":1, "target":0, "master":false},
            {"track":1, "source":0, "target":0, "master":true}
        ]
    })).unwrap();
    let data = Frame {
        step_sequencer: None,
        pattern_song: None,
        pattern_sequencer: None,
        active_notes: &[],
        range: None,
        language: "ja",
        audio: None,
        clips: None,
        tracks: None,
        signal_graph: Some(&graph),
        voicevox: None,
        buffers: None,
        audio_comparison: None,
    };
    let ctx = context();
    let mut extensions = Extensions::default();
    let mut draw = |ui: &mut egui::Ui| extensions.show(crate::extension::SIGNAL_GRAPH, ui, &data);
    let initial = frame(&ctx, 0.0, vec![], &mut draw);
    let text = |shapes: &[Shape], label: &str| {
        shapes.iter().find_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == label => Some(text.visual_bounding_rect()),
            _ => None,
        })
    };
    for label in [
        "Source",
        "Branch A",
        "Branch B",
        "Track 0",
        "Master",
        "メインミックス",
        "Device",
        "Input",
        "Output",
        "Track 1 · Drums",
    ] {
        assert!(text(&initial, label).is_some(), "missing {label}");
    }
    let gains: Vec<_> = initial
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == "Track Volume" => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
        .collect();
    assert_eq!(gains.len(), 2);
    assert_eq!(gains[0].center().x, gains[1].center().x);
    assert!(gains[1].right() < text(&initial, "Analyser").unwrap().left());
    let mute_color = ctx.style_of(ctx.theme()).visuals.warn_fg_color;
    let mute_border = |gain: Rect| {
        initial.iter().any(|shape| {
            matches!(shape, Shape::Rect(rect)
                if rect.rect.contains(gain.center())
                    && rect.stroke.color == mute_color)
        })
    };
    assert!(!mute_border(gains[0]));
    assert!(mute_border(gains[1]));
    let inputs: Vec<_> = initial
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == "Input" => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .collect();
    let solo_color = ctx.style_of(ctx.theme()).visuals.selection.stroke.color;
    let solo_border = |input| {
        initial.iter().any(|shape| {
        matches!(shape, Shape::Rect(rect) if rect.rect.contains(input) && rect.stroke.color == solo_color)
    })
    };
    assert_eq!(inputs.len(), 3);
    assert!(!solo_border(inputs[0]));
    assert!(solo_border(inputs[1]));
    assert!(!solo_border(inputs[2]));
    let route_count = |shapes: &[Shape]| {
        shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Path(path) if path.points.len() == 4))
            .count()
    };
    assert_eq!(
        route_count(&initial),
        4,
        "three mixer edges and one Master-to-device edge"
    );
    assert!(
        initial
            .iter()
            .any(|shape| matches!(shape, Shape::Path(path) if path.points.len() == 6))
    );
    let midi = [
        Color32::from_rgb(246, 185, 92),
        Color32::from_rgb(147, 86, 11),
    ];
    let has_midi_wire = |shapes: &[Shape]| {
        shapes.iter().any(|shape| {
            matches!(shape, Shape::CubicBezier(wire)
                if midi.iter().any(|color| wire.stroke.color == ColorMode::Solid(color.gamma_multiply(0.32))))
        })
    };
    assert!(has_midi_wire(&initial));
    let pointer = |pos, button, pressed| {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    let click = |pos, pressed| pointer(pos, PointerButton::Primary, pressed);
    let master = text(&initial, "Master").unwrap().center();
    let track = text(&initial, "Track 0").unwrap().center();
    frame(&ctx, 0.1, click(master, true), &mut draw);
    frame(&ctx, 0.2, click(master, false), &mut draw);
    frame(&ctx, 0.3, click(track, true), &mut draw);
    frame(&ctx, 0.4, click(track, false), &mut draw);
    assert_eq!(graph.clicked_plugin.take(), None);
    assert_eq!(graph.clicked_track_volume.take(), None);
    let after_clicks = frame(&ctx, 0.5, vec![], &mut draw);
    for label in ["Source", "Branch A", "Master", "Device"] {
        assert_eq!(text(&after_clicks, label), text(&initial, label));
    }
    assert!(has_midi_wire(&after_clicks));
    assert_eq!(route_count(&after_clicks), route_count(&initial));

    let route_origin = |shapes: &[Shape]| {
        shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Path(path) if path.points.len() == 4 => Some(path.points[0]),
                _ => None,
            })
            .unwrap()
    };
    let anchor = track + egui::vec2(65.0, 0.0);
    let wheel = |delta| Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, delta),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    };
    let zoomed = frame(
        &ctx,
        0.6,
        vec![Event::PointerMoved(anchor), wheel(1.0)],
        &mut draw,
    );
    let expected = anchor + (route_origin(&after_clicks) - anchor) * 1.25;
    assert!(route_origin(&zoomed).distance(expected) < 0.01);

    let movement = egui::vec2(-40.0, -20.0);
    frame(
        &ctx,
        0.7,
        vec![Event::PointerButton {
            pos: anchor,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
        &mut draw,
    );
    let dragged = frame(
        &ctx,
        0.8,
        vec![Event::PointerMoved(anchor + movement)],
        &mut draw,
    );
    let moved = expected + movement;
    assert!(route_origin(&dragged).distance(moved) < 0.01);
    frame(
        &ctx,
        0.9,
        vec![Event::PointerButton {
            pos: anchor + movement,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
        &mut draw,
    );
    let zoomed_out = frame(
        &ctx,
        1.0,
        vec![Event::PointerMoved(anchor), wheel(-1.0)],
        &mut draw,
    );
    let expected = anchor + (moved - anchor) / 1.25;
    assert!(route_origin(&zoomed_out).distance(expected) < 0.01);
    let fit = text(&zoomed_out, "全体").unwrap().center();
    frame(&ctx, 1.1, click(fit, true), &mut draw);
    let refitted = frame(&ctx, 1.2, click(fit, false), &mut draw);
    let track = lane_bounds(&refitted, text(&refitted, "Track 0").unwrap());
    let device = lane_bounds(&refitted, text(&refitted, "Device").unwrap());
    assert!(device.right() < 400.0 && track.left() > 0.0);
    assert!(
        device.right() - track.left() > 340.0,
        "Fit uses the pane width"
    );
    assert!(((device.right() + track.left()) * 0.5 - 200.0).abs() < 1.0);

    let synth = text(&refitted, "Source").unwrap().center();
    frame(&ctx, 1.3, click(synth, true), &mut draw);
    frame(&ctx, 1.4, click(synth, false), &mut draw);
    assert_eq!(graph.clicked_plugin.take(), Some(42));
    let gain = text(&refitted, "Track Volume").unwrap().center();
    frame(&ctx, 1.5, click(gain, true), &mut draw);
    frame(&ctx, 1.6, click(gain, false), &mut draw);
    assert_eq!(graph.clicked_plugin.take(), None);
    assert_eq!(graph.clicked_track_volume.take(), Some(0));
    let drums_gain = refitted
        .iter()
        .rev()
        .find_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == "Track Volume" => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap();
    frame(&ctx, 1.7, click(drums_gain, true), &mut draw);
    frame(&ctx, 1.8, click(drums_gain, false), &mut draw);
    assert_eq!(graph.clicked_track_volume.take(), Some(1));

    let inputs: Vec<_> = refitted
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == "Input" => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .collect();
    for (input, expected) in inputs.into_iter().zip([Some(0), Some(1), None]) {
        frame(&ctx, 1.9, click(input, true), &mut draw);
        frame(&ctx, 2.0, click(input, false), &mut draw);
        assert_eq!(graph.clicked_track_input.take(), expected);
    }
    let effect = text(&refitted, "Branch A").unwrap().center();
    for (pos, expected) in [(effect, Some(43)), (synth, None)] {
        frame(
            &ctx,
            2.1,
            pointer(pos, PointerButton::Secondary, true),
            &mut draw,
        );
        frame(
            &ctx,
            2.2,
            pointer(pos, PointerButton::Secondary, false),
            &mut draw,
        );
        assert_eq!(graph.clicked_effect_bypass.take(), expected);
        assert_eq!(graph.clicked_plugin.take(), None);
    }
    frame(&ctx, 2.3, click(effect, true), &mut draw);
    frame(&ctx, 2.4, click(effect, false), &mut draw);
    assert_eq!(graph.clicked_plugin.take(), Some(43));
    assert_eq!(graph.clicked_effect_bypass.take(), None);

    controls::check(&ctx, &graph, &refitted, &mut draw);
}

#[test]
fn signal_graph_hover_shows_wire_endpoints_and_node_details() {
    let graph = serde_json::from_value(json!({
        "tracks": [{
            "index": 0, "name": "Keys",
            "clips": [
                {"kind": "audio", "name": "Take.wav", "muted": false},
                {"kind": "midi", "name": "Arpeggio", "muted": false}
            ],
            "nodes": [{"id": "synth", "name": "Synth", "plugin_format": "CLAP",
                       "patch_name": "Glass Keys", "patch_details": ["NAM Room Capture"], "bypassed": false}],
            "inputs": 1, "outputs": 1, "muted": false, "solo": false,
            "edges": [
                {"event": true, "source":{"kind":"input", "bus":0}, "target":{"kind":"node", "id":"synth", "bus":0}},
                {"event": false, "source":{"kind":"input", "bus":0}, "target":{"kind":"node", "id":"synth", "bus":0}},
                {"event": false, "source":{"kind":"node", "id":"synth", "bus":0}, "target":{"kind":"output", "bus":0}}
            ]
        }],
        "device": {"name": "Studio Speakers", "sample_rate": 48000, "channels": 2},
        "routes": [{"track":0, "source":0, "target":0, "master":false}]
    })).unwrap();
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
    let ctx = context();
    let mut extensions = Extensions::default();
    let mut draw = |ui: &mut egui::Ui| extensions.show(crate::extension::SIGNAL_GRAPH, ui, &data);
    let initial = frame(&ctx, 0.0, vec![], &mut draw);
    let text = |shapes: &[Shape], label: &str| {
        shapes.iter().find_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == label => Some(text.visual_bounding_rect()),
            _ => None,
        })
    };
    let wires: Vec<_> = initial
        .iter()
        .filter_map(|shape| match shape {
            Shape::CubicBezier(wire) => Some(wire.points[0].lerp(wire.points[3], 0.5)),
            _ => None,
        })
        .collect();
    assert_eq!(wires.len(), 3);
    let device_wire = initial
        .iter()
        .filter_map(|shape| match shape {
            Shape::Path(path) if path.points.len() == 4 => {
                Some(path.points[0].lerp(path.points[1], 0.5))
            }
            _ => None,
        })
        .next_back()
        .unwrap();
    let mut time = 0.0;
    let mut hover = |pos| {
        time += 0.25;
        frame(&ctx, time, vec![Event::PointerMoved(pos)], &mut draw);
        frame(&ctx, time + 0.05, vec![], &mut draw);
        frame(&ctx, time + 0.1, vec![], &mut draw)
    };
    let event = hover(wires[0]);
    assert!(text(&event, "From").unwrap().right() < text(&event, "To").unwrap().left());
    assert!(text(&event, "MIDI / UMP · Bus 0").is_some());
    let heading = text(&event, "Synth (CLAP)").unwrap();
    let patch = text(&event, "Glass Keys").unwrap();
    assert!(heading.bottom() < patch.top());
    assert!(text(&event, "MIDI clip (UMP) · Arpeggio").is_some());
    assert!(text(&event, "Audio clip · Take.wav").is_none());

    let audio = hover(wires[1]);
    assert!(text(&audio, "Audio · Bus 0").is_some());
    assert!(text(&audio, "Audio clip · Take.wav").is_some());
    assert!(text(&audio, "MIDI clip (UMP) · Arpeggio").is_none());

    let input = hover(text(&initial, "Input").unwrap().center());
    assert!(text(&input, "Audio clip · Take.wav").is_some());
    assert!(text(&input, "MIDI clip (UMP) · Arpeggio").is_some());

    let synth = hover(text(&initial, "Synth").unwrap().center());
    let heading = text(&synth, "Synth (CLAP)").unwrap();
    let patch = text(&synth, "Glass Keys").unwrap();
    let detail = text(&synth, "NAM Room Capture").unwrap();
    assert!(heading.bottom() < patch.top());
    assert!(patch.bottom() < detail.top());
    assert!(text(&synth, "Format CLAP").is_none());
    assert!(text(&synth, "Patch Glass Keys").is_none());

    let device = hover(device_wire);
    assert!(text(&device, "From").is_some());
    assert!(text(&device, "To").is_some());
    assert!(text(&device, "Studio Speakers").is_some());
    assert!(text(&device, "48000 Hz · 2 channels").is_some());
}
