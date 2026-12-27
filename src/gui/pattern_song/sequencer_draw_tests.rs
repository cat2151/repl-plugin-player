//! `builtin/pattern-sequencer` drawn headless through the app's loader in a 400 px wide
//! frame: every measure of a four-measure pattern side by side, numbered from 1 in each
//! measure with a strong line where it starts, and a sideways scroll that reaches the last
//! step while the row names stay at the left.
use crate::extension::tests::{context, frame};
use crate::extension::{Extensions, PATTERN_SEQUENCER};
use eframe::egui::{self, Color32, Rect, epaint::Shape};
use pattern_song::{Event, MEASURE_TICKS, Meter, Pattern, sequencer};
use repl_extension_api::{
    Frame,
    pattern_sequencer::{Action, PatternSequencerPane},
};
use std::cell::Cell;

const NOTE: Color32 = Color32::from_rgb(166, 226, 46);
const ORANGE: Color32 = Color32::from_rgb(0xfd, 0x97, 0x1f);
const BAR: Color32 = Color32::from_gray(235);

/// Four measures with E4 on the third measure's first step.
fn pattern() -> Pattern {
    let start = 2 * MEASURE_TICKS;
    Pattern {
        id: 1,
        container: "t1".into(),
        name: "Pattern 1".into(),
        meters: vec![Meter::FOUR_FOUR; 4],
        events: vec![
            Event {
                tick: start,
                words: vec![0x4090_4000, 0xc800_0000],
            },
            Event {
                tick: start + MEASURE_TICKS / 16,
                words: vec![0x4080_4000, 0],
            },
        ],
    }
}

/// The shapes of the last of `frames` frames of the pane with its cursor on `step`.
fn draw(step: usize, playing: Option<u64>, frames: usize) -> Vec<Shape> {
    let ctx = context();
    let mut extensions = Extensions::default();
    let mut pane = sequencer::Pane::default();
    pane.open(1);
    pane.step = step;
    let shown = sequencer::view(&mut pane, &pattern(), None, playing);
    let gesture = Cell::default();
    let actions: Cell<Vec<Action>> = Cell::default();
    let mut shapes = vec![];
    for time in 0..frames {
        shapes = frame(&ctx, time as f64 * 0.05, vec![], |ui| {
            let data = Frame {
                pattern_sequencer: Some(PatternSequencerPane {
                    grid: Some(&shown.grid),
                    bars: &shown.bars,
                    track: "Track 0",
                    pattern: "Pattern 1",
                    rows: shown.rows,
                    zoom: 1.0,
                    focus: egui::Id::unique("pattern-sequencer-tests"),
                    gesture: &gesture,
                    actions: &actions,
                }),
                step_sequencer: None,
                pattern_song: None,
                active_notes: &[],
                range: None,
                language: "en",
                audio: None,
                audio_comparison: None,
                clips: None,
                tracks: None,
                signal_graph: None,
                voicevox: None,
                buffers: None,
            };
            extensions.show(PATTERN_SEQUENCER, ui, &data);
        });
    }
    shapes
}

fn texts<'a>(shapes: &'a [Shape], needle: &'a str) -> impl Iterator<Item = Rect> + 'a {
    shapes.iter().filter_map(move |shape| match shape {
        Shape::Text(text) if text.galley.text() == needle => {
            Some(Rect::from_min_size(text.pos, text.galley.size()))
        }
        _ => None,
    })
}

/// The x of each line where a measure starts.
fn bars(shapes: &[Shape]) -> Vec<f32> {
    let lines = shapes.iter().filter_map(|shape| match shape {
        Shape::LineSegment { points, stroke } if stroke.color == BAR && stroke.width == 3.0 => {
            Some(points[0].x)
        }
        _ => None,
    });
    lines.collect()
}

fn notes(shapes: &[Shape]) -> Vec<Rect> {
    let found = shapes.iter().filter_map(|shape| match shape {
        Shape::Rect(r) if r.fill == NOTE => Some(r.rect),
        _ => None,
    });
    found.collect()
}

fn cursor(shapes: &[Shape]) -> Option<Rect> {
    shapes.iter().find_map(|shape| match shape {
        Shape::Rect(r) if r.stroke.color == ORANGE => Some(r.rect),
        _ => None,
    })
}

#[test]
fn every_measure_is_side_by_side_numbered_from_one_after_a_strong_line() {
    let shapes = draw(0, None, 2);
    let found = bars(&shapes);
    assert_eq!(found.len(), 4, "{found:?}");
    // A measure is 16 cells of 22 px and four gaps of 3 px.
    for pair in found.windows(2) {
        assert!(
            (pair[1] - pair[0] - (16.0 * 22.0 + 4.0 * 3.0)).abs() < 0.5,
            "{found:?}"
        );
    }
    for number in ["1", "16"] {
        assert_eq!(texts(&shapes, number).count(), 4, "{number}");
    }
    assert_eq!(texts(&shapes, "17").count(), 0);
    for name in ["Track 0", "Pattern 1", "Chromatic", "Chord"] {
        assert_eq!(texts(&shapes, name).count(), 1, "{name}");
    }
}

#[test]
fn the_last_step_is_reached_sideways_and_the_names_stay_at_the_left() {
    let start = draw(0, None, 4);
    let name = |shapes: &[Shape]| texts(shapes, "E4").next().expect("E4 is drawn");
    let first = cursor(&start).expect("a cursor at step 0");
    let shapes = draw(63, None, 4);
    let last = cursor(&shapes).expect("a cursor at step 63");
    assert!(last.right() <= 400.0, "{last:?} is past the frame");
    assert!(
        last.left() > name(&shapes).right(),
        "{last:?} under the names"
    );
    // The names did not scroll with the cells.
    assert!((name(&shapes).left() - name(&start).left()).abs() < 0.5);
    assert!(
        first.left() > name(&start).right(),
        "{first:?} under the names"
    );
    // The grid scrolled by most of its 1450 px.
    let (from, to) = (bars(&start)[0], bars(&shapes)[0]);
    assert!(
        to < from - 900.0,
        "the first measure moved from {from} to {to}"
    );
    // Cells out of view are not drawn; with the cursor in the third measure, its note is,
    // right after the measure's line.
    assert_eq!(notes(&start), []);
    let third = draw(33, None, 4);
    let note = notes(&third);
    assert_eq!(note.len(), 1, "{note:?}");
    let line = bars(&third)[2];
    assert!(
        (note[0].left() - line - 2.5).abs() < 0.5,
        "{note:?} after {line}"
    );
}

#[test]
fn the_playhead_is_a_line_in_its_measure() {
    let line = |shapes: &[Shape]| {
        shapes.iter().find_map(|shape| match shape {
            Shape::LineSegment { points, stroke } if stroke.color == ORANGE => Some(points[0].x),
            _ => None,
        })
    };
    assert_eq!(line(&draw(0, None, 2)), None);
    let shapes = draw(0, Some(MEASURE_TICKS / 16), 2);
    let x = line(&shapes).expect("no playing line");
    let two = texts(&shapes, "2").next().unwrap();
    assert!((x - two.center().x).abs() < 1.0, "{x} vs {two:?}");
}
