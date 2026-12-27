//! `builtin/pattern-list` and `builtin/song` drawn headless through the app's loader: the
//! playhead's line in the sounding pattern and in the Song's playing measure.
use crate::extension::tests::{context, frame};
use crate::extension::{Extensions, PATTERN_LIST, SONG};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, epaint::Shape};
use repl_extension_api::{
    Frame,
    clips::Track,
    pattern_song::{LaneEntry, PatternEntry, PatternNote, PatternSongPane, PlacementEntry},
};
use std::cell::Cell;

const PLAYING: Stroke = Stroke {
    width: 2.0,
    color: Color32::from_rgb(0xfd, 0x97, 0x1f),
};

/// The first track's color: cat-smf-editor's first track with notes, after its conductor.
const TRACK_0: Color32 = Color32::from_rgb(0xf9, 0x26, 0x72);

/// Pattern 1 (C4 then E4) a quarter through, pattern 2 silent; pattern 1 placed at measure 1 of lane 3,
/// and the Song at `at` measures from its start or pattern 1 auditioned.
fn draw(name: &str, at: Option<f32>, auditioning: Option<u64>) -> Vec<Shape> {
    let ctx = context();
    let mut extensions = Extensions::default();
    let tracks = [Track {
        track_id: "t".into(),
        label: "Track 0".into(),
    }];
    let pattern = |id, playing| PatternEntry {
        id,
        track_id: "t".into(),
        name: format!("Pattern {id}"),
        measures: 1,
        notes: if id == 1 {
            vec![
                PatternNote {
                    pitch: 60,
                    start: 0.0,
                    end: 0.5,
                },
                PatternNote {
                    pitch: 64,
                    start: 0.5,
                    end: 1.0,
                },
            ]
        } else {
            vec![]
        },
        playing,
    };
    let patterns = [pattern(1, Some(0.25)), pattern(2, None)];
    let lanes = [LaneEntry {
        id: 3,
        name: "Lane 1".into(),
    }];
    let placements = [PlacementEntry {
        id: 4,
        lane: 3,
        pattern: 1,
        measure: 1,
        measures: 1,
        disabled: false,
    }];
    let actions = Cell::default();
    let mut shapes = vec![];
    for time in [0.0, 0.05] {
        shapes = frame(&ctx, time, vec![], |ui| {
            let data = Frame {
                step_sequencer: None,
                pattern_song: Some(PatternSongPane {
                    tracks: &tracks,
                    removable: &[],
                    patterns: &patterns,
                    auditioning,
                    scenes: &[],
                    auditioning_scene: None,
                    lanes: &lanes,
                    placements: &placements,
                    playing_at: at,
                    repeat: None,
                    actions: &actions,
                    focus: egui::Id::unique("pattern-song-tests"),
                    keys: &[],
                    error: None,
                }),
                active_notes: &[],
                range: None,
                language: "en",
                audio: None,
                audio_comparison: None,
                clips: None,
                tracks: None,
                signal_graph: None,
                pattern_sequencer: None,
                voicevox: None,
                buffers: None,
            };
            extensions.show(name, ui, &data);
        });
    }
    shapes
}

fn lines(shapes: &[Shape]) -> Vec<[Pos2; 2]> {
    let lines = shapes.iter().filter_map(|shape| match shape {
        Shape::LineSegment { points, stroke } if *stroke == PLAYING => Some(*points),
        _ => None,
    });
    lines.collect()
}

fn text_rect(shapes: &[Shape], needle: &str) -> Rect {
    let found = shapes.iter().find_map(|shape| match shape {
        Shape::Text(text) if text.galley.text() == needle => {
            Some(Rect::from_min_size(text.pos, text.galley.size()))
        }
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{needle:?} is not drawn"))
}

#[test]
fn the_sounding_pattern_has_a_line_where_the_playhead_is_through_it() {
    let shapes = draw(PATTERN_LIST, None, None);
    let found = lines(&shapes);
    assert_eq!(found.len(), 1, "{found:?}");
    let first = text_rect(&shapes, "Pattern 1");
    let second = text_rect(&shapes, "Pattern 2");
    // A quarter through the button, which is a little wider than its text.
    let x = found[0][0].x;
    assert!(x > first.left() && x < first.center().x, "{x} in {first:?}");
    assert!(x < second.left());
}

#[test]
fn the_song_has_a_line_where_the_playhead_is_through_its_measure() {
    // A quarter through measure 2.
    let shapes = draw(SONG, Some(1.25), None);
    let found = lines(&shapes);
    assert_eq!(found.len(), 1, "{found:?}");
    // A column starts at its left-aligned measure number; the grid's spacing is 2.
    let (from, to) = (
        text_rect(&shapes, "2").left(),
        text_rect(&shapes, "3").left() - 2.0,
    );
    let lane = text_rect(&shapes, "Lane 1");
    let x = found[0][0].x;
    assert!(
        (x - (from + (to - from) / 4.0)).abs() < 1.0,
        "{x} in {from}..{to}"
    );
    assert!(found[0][0].y <= lane.center().y && found[0][1].y >= lane.center().y);
    assert!(lines(&draw(SONG, None, None)).is_empty());
}

#[test]
fn the_song_follows_the_auditioned_pattern_where_it_is_placed() {
    let shapes = draw(SONG, None, Some(1));
    let found = lines(&shapes);
    assert_eq!(found.len(), 1, "{found:?}");
    // A quarter through measure 1, where pattern 1 is placed.
    let (from, to) = (
        text_rect(&shapes, "1").left(),
        text_rect(&shapes, "2").left() - 2.0,
    );
    let x = found[0][0].x;
    assert!(
        (x - (from + (to - from) / 4.0)).abs() < 1.0,
        "{x} in {from}..{to}"
    );
}

/// The onset marks: rects filled with the track's color itself.
fn onsets(shapes: &[Shape]) -> Vec<Rect> {
    let found = shapes.iter().filter_map(|shape| match shape {
        Shape::Rect(r) if r.fill == TRACK_0 => Some(r.rect),
        _ => None,
    });
    found.collect()
}

#[test]
fn a_pattern_draws_its_notes_in_its_track_color_low_to_high() {
    for name in [PATTERN_LIST, SONG] {
        let found = onsets(&draw(name, None, None));
        assert_eq!(found.len(), 2, "{name}: {found:?}");
        let (c4, e4) = (found[0], found[1]);
        assert!(
            c4.left() < e4.left() && c4.top() > e4.top(),
            "{name}: {found:?}"
        );
    }
}
