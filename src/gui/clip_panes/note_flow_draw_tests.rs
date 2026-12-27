//! `builtin/note-flow` drawn headless through the app's loader.
use crate::extension::Extensions;
use crate::extension::tests::{context, frame};
use eframe::egui::{Color32, Rect, epaint::Shape};
use repl_extension_api::{
    Frame,
    clips::{ClipPane, Note, Track},
};
use std::cell::Cell;

/// C is the tonic of the default C major: Monokai cyan.
const TONIC_CYAN: Color32 = Color32::from_rgb(0x66, 0xd9, 0xef);

/// The note rectangles of a C filled with the tonic color at `alpha`, left to right.
fn notes(shapes: &[Shape], alpha: f32) -> Vec<Rect> {
    let fill = TONIC_CYAN.gamma_multiply(alpha);
    let mut found: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.left().total_cmp(&b.left()));
    found
}

/// One C from beat 0 to 1 in a 4-beat loop, drawn with the playhead at `playhead`.
fn draw(playhead: f64) -> (Vec<Shape>, f32) {
    draw_pitch(60, playhead)
}

fn draw_pitch(pitch: u8, playhead: f64) -> (Vec<Shape>, f32) {
    let ctx = context();
    let mut extensions = Extensions::default();
    let tracks = [Track {
        track_id: "t".into(),
        label: "Track 0".into(),
    }];
    let notes = [Note {
        pitch,
        start: 0.0,
        end: 1.0,
    }];
    let selected = Cell::new(Some(0));
    let mut center = 0.0;
    let shapes = frame(&ctx, 0.0, vec![], |ui| {
        center = ui.max_rect().center().x;
        let data = Frame {
            step_sequencer: None,
            pattern_song: None,
            pattern_sequencer: None,
            active_notes: &[],
            range: None,
            language: "en",
            audio: None,
            tracks: None,
            signal_graph: None,
            voicevox: None,
            buffers: None,
            audio_comparison: None,
            clips: Some(ClipPane {
                tracks: &tracks,
                selected: &selected,
                notes: &notes,
                events: &[],
                signatures: &[],
                playhead,
                playing: true,
                repeat: Some((0.0, 4.0)),
                requests: &Cell::default(),
                focus: eframe::egui::Id::NULL,
                keys: &[],
                reveal: None,
            }),
        };
        extensions.show("builtin/note-flow", ui, &data);
    });
    (shapes, center)
}

/// The loop's C is drawn once behind now and again ahead of it, and both flow left.
#[test]
fn loop_repeats_notes_ahead_of_now_and_they_flow_left() {
    let (before, center) = draw(3.5);
    let (past, future) = (notes(&before, 0.35), notes(&before, 0.9));
    assert_eq!((past.len(), future.len()), (1, 1), "{past:?} {future:?}");
    assert!(past[0].right() < center && center < future[0].left());
    // One beat apart in the loop: the next turn is 4 beats after the first.
    let beat = (future[0].left() - past[0].left()) / 4.0;
    assert!((past[0].width() - beat).abs() < 3.0, "{past:?} {beat}");

    let (after, _) = draw(3.6);
    let (moved_past, moved_future) = (notes(&after, 0.35), notes(&after, 0.9));
    assert!(moved_past[0].left() < past[0].left());
    assert!(moved_future[0].left() < future[0].left());
}

/// The note under the playhead is drawn lit, in neither the past nor the future color.
#[test]
fn the_sounding_note_is_lit() {
    let (shapes, center) = draw(0.5);
    let lit = TONIC_CYAN.lerp_to_gamma(Color32::WHITE, 0.35);
    let sounding: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.fill == lit => Some(rect.rect),
            _ => None,
        })
        .collect();
    assert_eq!(sounding.len(), 1, "{sounding:?}");
    assert!(sounding[0].left() < center && center < sounding[0].right());
}

/// In C major a fifth above the tonic leaves cyan toward green, as in cat-smf-editor.
#[test]
fn colors_follow_the_fifth_circle_from_c_major() {
    let (shapes, _) = draw_pitch(67, 3.5);
    let green_side = Color32::from_rgb(0x2e, 0xe5, 0xd2).gamma_multiply(0.9);
    assert!(
        shapes
            .iter()
            .any(|shape| matches!(shape, Shape::Rect(rect) if rect.fill == green_side))
    );
    assert!(notes(&shapes, 0.9).is_empty());
}
