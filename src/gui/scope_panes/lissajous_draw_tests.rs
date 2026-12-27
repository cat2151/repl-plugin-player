//! `builtin/lissajous` drawn headless through the app's loader.
use crate::extension::Extensions;
use crate::extension::tests::{context, frame};
use eframe::egui::{Color32, Pos2, Shape, epaint::ColorMode};
use repl_extension_api::{
    Frame,
    audio::{AudioPane, Direction, Endpoint, Lissajous, Source},
};
use std::cell::Cell;

/// The drawn line's points for `samples`.
fn draw(samples: &[[f32; 2]]) -> Vec<Pos2> {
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
    let selected = Cell::new(Some(0));
    let shapes = frame(&ctx, 0.0, vec![], |ui| {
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
                spectrum: None,
                lissajous: Some(Lissajous { samples }),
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
        extensions.show("builtin/lissajous", ui, &data);
    });
    shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Path(path) if path.stroke.color == ColorMode::Solid(Color32::LIGHT_GREEN) => {
                Some(path.points.clone())
            }
            _ => None,
        })
        .unwrap()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// As cat-plugin-player: rotated 45 degrees, with both channels on one peak scale.
#[test]
fn stereo_phase_and_balance_survive_auto_scale() {
    let mono = draw(&[[-0.01, -0.01], [0.01, 0.01]]);
    assert!(
        close(mono[0].x, mono[1].x) && mono[1].y < mono[0].y,
        "{mono:?}"
    );
    let anti_phase = draw(&[[-0.01, 0.01], [0.01, -0.01]]);
    assert!(
        close(anti_phase[0].y, anti_phase[1].y) && anti_phase[1].x < anti_phase[0].x,
        "{anti_phase:?}"
    );
    // Quiet mono and full-scale left only reach the same height.
    let left = draw(&[[-1.0, 0.0], [1.0, 0.0]]);
    let (dx, dy) = (left[1].x - left[0].x, left[1].y - left[0].y);
    assert!(dx < 0.0 && close(dx, dy), "{left:?}");
    assert!(
        close(-dy, (mono[0].y - mono[1].y) / 2.0),
        "{left:?} {mono:?}"
    );
}

#[test]
fn silence_and_invalid_audio_are_drawn_at_the_center() {
    let points = draw(&[[0.0, f32::NAN], [f32::INFINITY, f32::NEG_INFINITY]]);
    assert_eq!(points[0], points[1]);
    let silence = draw(&[[0.0; 2], [0.0; 2]]);
    assert_eq!(silence[0], points[0]);
}
