//! `builtin/spectrum` drawn headless through the app's loader.
use crate::extension::Extensions;
use crate::extension::tests::{context, frame};
use eframe::egui::{Color32, Shape, epaint::ColorMode};
use repl_extension_api::{
    Frame,
    audio::{AudioPane, Direction, Endpoint, Source, Spectrum},
};
use std::cell::Cell;

const GRID: Color32 = Color32::from_gray(45);

/// A 4096-point spectrum at 40960 Hz has 10 Hz bins; only `peak_hz` rises above the floor.
fn draw(peak_hz: usize) -> Vec<Shape> {
    let ctx = context();
    let mut extensions = Extensions::default();
    let sources = [Source {
        endpoint: Endpoint {
            track_id: "t".into(),
            node_id: Some("n".into()),
            direction: Direction::Output,
            bus: 0,
        },
        label: "Track 0".into(),
    }];
    let mut bins = vec![[-100.0_f32; 2]; 2049];
    bins[peak_hz / 10] = [0.0, -100.0];
    let selected = Cell::new(Some(0));
    frame(&ctx, 0.0, vec![], |ui| {
        let data = Frame {
            step_sequencer: None,
            pattern_song: None,
            pattern_sequencer: None,
            active_notes: &[],
            range: None,
            language: "en",
            audio: Some(AudioPane {
                sources: &sources,
                selected: &selected,
                waveform: None,
                spectrum: Some(Spectrum {
                    bins: &bins,
                    sample_rate: 40_960,
                }),
                lissajous: None,
                spectrogram: None,
                pitches: &[],
            }),
            tracks: None,
            signal_graph: None,
            voicevox: None,
            buffers: None,
            audio_comparison: None,
            clips: None,
        };
        extensions.show("builtin/spectrum", ui, &data);
    })
}

/// The left channel's line: its points.
fn left(shapes: &[Shape]) -> Option<Vec<eframe::egui::Pos2>> {
    shapes.iter().find_map(|shape| match shape {
        Shape::Path(path) if path.stroke.color == ColorMode::Solid(Color32::LIGHT_GREEN) => {
            Some(path.points.clone())
        }
        _ => None,
    })
}

/// Vertical grid lines, left to right: 20, 50, 100, 200, 500, 1k, 5k, 10k, 15k, 20k Hz.
fn frequency_grid(shapes: &[Shape]) -> Vec<f32> {
    let mut found: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::LineSegment { points, stroke }
                if stroke.color == GRID && points[0].x == points[1].x =>
            {
                Some(points[0].x)
            }
            _ => None,
        })
        .collect();
    found.sort_by(f32::total_cmp);
    found
}

/// The axis is logarithmic below 1 kHz and linear above it, as in cat-plugin-player.
#[test]
fn peaks_are_drawn_on_their_frequency_grid_line() {
    for (hz, line) in [(100, 2), (1_000, 5), (10_000, 7)] {
        let shapes = draw(hz);
        let grid = frequency_grid(&shapes);
        assert_eq!(grid.len(), 10, "{grid:?}");
        let points = left(&shapes).unwrap();
        let peak = points.iter().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        assert!(
            (peak.x - grid[line]).abs() < 1.0,
            "{hz} Hz: {peak:?} {grid:?}"
        );
    }
    let quarter = frequency_grid(&draw(1_000));
    assert!((quarter[5] - quarter[0] - (quarter[9] - quarter[5])).abs() < 1.0);
}
