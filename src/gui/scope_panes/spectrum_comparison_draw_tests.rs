use crate::extension::tests::{context, frame};
use crate::extension::{EFFECT_COMPARISONS, Extensions};
use eframe::egui::{Color32, Rect, Shape, epaint::ColorMode};
use repl_extension_api::{
    Frame,
    audio::{AudioComparison, ComparisonFrame, LissajousFrame, SpectrumFrame, SpectrumPair},
};
use std::cell::Cell;

#[test]
fn draws_colored_overlay_and_signed_curve_from_the_louder_channel() {
    let orange = Color32::from_rgb(253, 151, 31);
    let blue = Color32::from_rgb(102, 217, 239);
    let spectrum = |bins| SpectrumFrame {
        bins,
        sample_rate: 48_000,
    };
    let sources = Vec::new();
    let selected = Cell::new([None; 2]);
    let pair = SpectrumPair {
        pre: spectrum(vec![
            [0.0; 2],
            [-30.0, -85.0],
            [-80.0, -10.0],
            [-10.0, -80.0],
            [-30.0, -70.0],
            [0.0; 2],
        ]),
        post: spectrum(vec![
            [0.0; 2],
            [-85.0, -10.0],
            [-30.0, -80.0],
            [-80.0, -10.0],
            [-70.0, -30.0],
            [0.0; 2],
        ]),
    };
    let comparison = ComparisonFrame {
        spectra: Some(pair),
        lissajous: std::array::from_fn(|_| LissajousFrame { samples: vec![] }),
        gain: vec![],
    };
    let data = Frame {
        step_sequencer: None,
        pattern_song: None,
        pattern_sequencer: None,
        active_notes: &[],
        range: None,
        language: "en",
        audio: None,
        audio_comparison: Some(AudioComparison {
            sources: &sources,
            selected: &selected,
            frame: Some(&comparison),
        }),
        clips: None,
        tracks: None,
        signal_graph: None,
        voicevox: None,
        buffers: None,
    };
    let ctx = context();
    let mut extensions = Extensions::default();
    let [overlay, delta] = [EFFECT_COMPARISONS[0], EFFECT_COMPARISONS[1]]
        .map(|name| frame(&ctx, 1.0, vec![], |ui| extensions.show(name, ui, &data)));
    for color in [orange, blue] {
        assert!(overlay.iter().any(|shape| {
            matches!(shape, Shape::Mesh(mesh) if mesh.vertices.iter().any(|vertex| vertex.color == color))
        }));
    }
    assert!(
        overlay
            .iter()
            .any(|shape| matches!(shape, Shape::Path(path) if path.stroke.width > 2.0))
    );
    let zero = delta
        .iter()
        .find_map(|shape| match shape {
            Shape::LineSegment { points, stroke } if stroke.color == Color32::from_gray(150) => {
                Some(points[0].y)
            }
            _ => None,
        })
        .unwrap();
    for (color, sign) in [(orange, 1.0), (blue, -1.0)] {
        let values: Vec<_> = delta
            .iter()
            .filter_map(|shape| match shape {
                Shape::LineSegment { points, stroke } if stroke.color == color => Some(points),
                _ => None,
            })
            .flatten()
            .map(|point| (zero - point.y) * sign)
            .collect();
        assert!(values.iter().all(|&value| value >= -0.001));
        assert!(values.iter().any(|&value| value > 1.0));
        assert!(values.iter().any(|&value| value.abs() < 0.001));
    }
}

#[test]
fn lissajous_overlay_colors_stereo_width_changes_and_shares_the_scale() {
    let gray = Color32::from_gray(150);
    let dark_gray = Color32::from_gray(84);
    let orange = Color32::from_rgb(253, 151, 31);
    let blue = Color32::from_rgb(102, 217, 239);
    let selected = Cell::new([None; 2]);
    let ctx = context();
    let mut extensions = Extensions::default();
    for (i, (pre, post, colors)) in [
        ([1.0, 1.0], [1.0, -1.0], [orange, gray]),
        ([1.0, -1.0], [1.0, 1.0], [gray, blue]),
        ([1.0, 0.0], [0.5, 0.0], [dark_gray, gray]),
        ([1.0, 1.0], [1.0, 1.0], [dark_gray, gray]),
        ([1.0, 1.0], [0.0, 0.0], [dark_gray, gray]),
    ]
    .into_iter()
    .enumerate()
    {
        let comparison = ComparisonFrame {
            spectra: None,
            lissajous: [pre, post].map(|peak| LissajousFrame {
                samples: vec![peak, peak.map(|value| -value)],
            }),
            gain: vec![],
        };
        let data = Frame {
            step_sequencer: None,
            pattern_song: None,
            pattern_sequencer: None,
            active_notes: &[],
            range: None,
            language: "en",
            audio: None,
            audio_comparison: Some(AudioComparison {
                sources: &[],
                selected: &selected,
                frame: Some(&comparison),
            }),
            clips: None,
            tracks: None,
            signal_graph: None,
            voicevox: None,
            buffers: None,
        };
        let shapes = frame(&ctx, 1.0 + i as f64, vec![], |ui| {
            extensions.show("builtin/lissajous-overlay", ui, &data);
        });
        let traces: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Path(path) if path.stroke.width == 2.5 || path.stroke.width == 1.25 => {
                    Some((&path.points, &path.stroke))
                }
                _ => None,
            })
            .collect();
        let [(back_points, back_stroke), (front_points, front_stroke)] = traces.as_slice() else {
            panic!("expected two Lissajous traces, got {}", traces.len());
        };
        assert_eq!(back_stroke.color, ColorMode::Solid(colors[0]));
        assert_eq!(front_stroke.color, ColorMode::Solid(colors[1]));
        if post == [0.5, 0.0] {
            let [pre, post] = [back_points, front_points].map(|p| p[0].distance(p[1]));
            assert!((pre - 2.0 * post).abs() < 0.001);
        }
        if pre == post {
            assert_eq!(back_points, front_points);
        }
    }
}

#[test]
fn gain_delta_draws_the_difference_above_the_shared_level_and_scrolls_left() {
    let selected = Cell::new([None; 2]);
    let mut comparison = ComparisonFrame {
        spectra: None,
        lissajous: std::array::from_fn(|_| LissajousFrame { samples: vec![] }),
        gain: vec![[-24.0, -12.0]],
    };
    let ctx = context();
    let mut extensions = Extensions::default();
    let mut draw = |time, comparison: &ComparisonFrame| {
        let data = Frame {
            step_sequencer: None,
            pattern_song: None,
            pattern_sequencer: None,
            active_notes: &[],
            range: None,
            language: "ja",
            audio: None,
            audio_comparison: Some(AudioComparison {
                sources: &[],
                selected: &selected,
                frame: Some(comparison),
            }),
            clips: None,
            tracks: None,
            signal_graph: None,
            voicevox: None,
            buffers: None,
        };
        frame(&ctx, time, vec![], |ui| {
            extensions.show("builtin/gain-delta", ui, &data);
        })
    };
    let orange = Color32::from_rgb(253, 151, 31);
    let blue = Color32::from_rgb(102, 217, 239);
    let gray = Color32::from_gray(145);
    let bars = |shapes: &[Shape], color| {
        let mut rects: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Mesh(mesh) => Some(mesh.vertices.as_chunks::<4>().0),
                _ => None,
            })
            .flatten()
            .filter(|quad| quad.iter().all(|vertex| vertex.color == color))
            .map(|quad| Rect::from_two_pos(quad[0].pos, quad[3].pos))
            .collect();
        rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
        rects
    };
    let first = draw(1.0, &comparison);
    let guides: Vec<_> = first
        .iter()
        .filter_map(|shape| match shape {
            Shape::LineSegment { points, .. } => Some(points),
            _ => None,
        })
        .collect();
    assert_eq!(guides.len(), 3);
    assert!(guides.iter().all(|[start, end]| start.y == end.y));
    let [original] = bars(&first, orange).try_into().unwrap();
    comparison.gain.push([-12.0, -24.0]);
    let second = draw(2.0, &comparison);
    let [older] = bars(&second, orange).try_into().unwrap();
    let [newest] = bars(&second, blue).try_into().unwrap();
    let common = bars(&second, gray);
    assert_eq!(original, newest);
    assert!(older.left() < newest.left());
    assert_eq!(older.right(), newest.left());
    assert_eq!(older.bottom(), common[0].top());
    assert_eq!(newest.bottom(), common[1].top());

    comparison.gain.push([-12.0, -12.0]);
    let third = draw(3.0, &comparison);
    let common = bars(&third, gray);
    assert_eq!(common.len(), 3);
    assert_eq!(common[2].top(), newest.top());
    assert_eq!(bars(&third, orange).len(), 1);
    assert_eq!(bars(&third, blue).len(), 1);
}
