//! The Track Overview pane as `builtin.dll` draws it, with positions computed by hand from
//! the notes: 96 px per beat, rows of 60 px, and each track's notes from two semitones
//! below its lowest to two above its highest.
use crate::extension::{Extensions, tests::context};
use eframe::egui::{self, Color32, Pos2, Rect, Shape};
use repl_extension_api::{
    Frame,
    clips::Signature,
    tracks::{Audio, Clip, Note, Track, Tracks},
};

const OVERVIEW: &str = "builtin/track-overview";
/// The Song's colors of places 0 and 2 (`pattern_card::color`).
const MELODY: Color32 = Color32::from_rgb(0xf9, 0x26, 0x72);
const KICK: Color32 = Color32::from_rgb(0xa6, 0xe2, 0x2e);
const SINGLE: Color32 = Color32::from_rgb(0xae, 0x81, 0xff);
const AUDIO_ONLY: Color32 = Color32::from_gray(160);
const EMPTY: Color32 = Color32::from_gray(40);
const BEAT: f32 = 96.0;
const ROW: f32 = 60.0;

fn note(pitch: u8, channel: u8, start: f64, end: f64) -> Note {
    Note {
        pitch,
        channel,
        start,
        end,
    }
}

fn clip(start: f64, end: f64, notes: Vec<Note>) -> Clip {
    Clip {
        start,
        end,
        muted: false,
        name: String::new(),
        notes,
        audio: None,
    }
}

fn track(label: &str, place: Option<usize>, clips: Vec<Clip>) -> Track {
    Track {
        id: label.into(),
        label: label.into(),
        plugins: String::new(),
        place,
        admitted_to_mix: true,
        clips,
    }
}

/// An audio track ahead of the rest, so the places differ from the indices.
fn project() -> Vec<Track> {
    let mut audio = clip(0.0, 8.0, vec![]);
    audio.audio = Some(Audio {
        path: "X:/takes/vox.wav".into(),
        read_seconds: 0.0,
    });
    let mut muted = clip(16.0, 18.0, vec![note(64, 0, 16.0, 17.0)]);
    muted.muted = true;
    let melody = clip(
        0.0,
        16.0,
        vec![
            note(60, 0, 0.0, 1.0),
            note(64, 0, 1.0, 2.5),
            note(62, 0, 4.0, 5.0),
            // Past the pane's right edge.
            note(62, 0, 30.0, 31.0),
        ],
    );
    let mut melody = track("Melody", Some(0), vec![melody, muted]);
    melody.plugins = "Surge XT → Delay".into();
    let mut intro = clip(8.0, 12.0, vec![note(67, 0, 8.0, 9.0)]);
    intro.name = "Intro".into();
    vec![
        track("Audio", None, vec![audio]),
        melody,
        track("Empty", Some(1), vec![]),
        track(
            "Kick",
            Some(2),
            vec![clip(
                0.0,
                4.0,
                vec![note(36, 9, 0.0, 1.0), note(36, 9, 2.0, 3.0)],
            )],
        ),
        track("Single", Some(3), vec![intro]),
    ]
}

pub(super) fn draw(tracks: &[Track], signatures: &[Signature], end: f64) -> Vec<Shape> {
    let ctx = context();
    let mut extensions = Extensions::default();
    let clicks = std::cell::Cell::default();
    let data = Frame {
        step_sequencer: None,
        pattern_song: None,
        pattern_sequencer: None,
        active_notes: &[],
        range: None,
        language: "en",
        audio: None,
        clips: None,
        tracks: Some(Tracks {
            tracks,
            signatures,
            end,
            playhead: 0.0,
            playing: false,
            repeat: None,
            tempo: 120.0,
            read_at: std::time::Instant::now(),
            read_playhead: 0.0,
            clicks: &clicks,
        }),
        signal_graph: None,
        voicevox: None,
        buffers: None,
        audio_comparison: None,
    };
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(2000.0, 600.0))),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| extensions.show(OVERVIEW, ui, &data));
        },
    );
    let mut shapes = vec![];
    for clipped in &output.shapes {
        super::track_overview_regression::reading::flatten(&clipped.shape, &mut shapes);
    }
    output.drop_without_applying_deltas();
    shapes
}

fn rects(shapes: &[Shape], fill: Color32) -> Vec<Rect> {
    let mut found: Vec<Rect> = (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.left().total_cmp(&b.left()));
    found
}

fn lines(shapes: &[Shape], color: Color32) -> Vec<f32> {
    let mut found: Vec<f32> = (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::LineSegment { points, stroke } if stroke.color == color => {
                (points[0].x == points[1].x).then_some(points[0].x)
            }
            _ => None,
        })
        .collect();
    found.sort_by(f32::total_cmp);
    found
}

fn text(shapes: &[Shape], wanted: &str) -> Option<Rect> {
    shapes.iter().find_map(|shape| match shape {
        Shape::Text(text) if text.galley.text() == wanted => {
            Some(Rect::from_min_size(text.pos, text.galley.size()))
        }
        _ => None,
    })
}

/// The row of the track whose lane has `color`: the widest rect of the lane's ground, less
/// the gap of 2 px above and below it.
fn row(shapes: &[Shape], color: Color32) -> Rect {
    let ground = rects(shapes, color.gamma_multiply(0.12));
    let lane = (ground.into_iter())
        .max_by(|a, b| a.width().total_cmp(&b.width()))
        .unwrap();
    lane.expand2(egui::vec2(0.0, 2.0))
}

fn assert_near(actual: Rect, expected: Rect) {
    let close = |a: Pos2, b: Pos2| (a - b).length() < 0.01;
    assert!(
        close(actual.min, expected.min) && close(actual.max, expected.max),
        "{actual:?} != {expected:?}"
    );
}

/// The rect from beats `start..end` and `top..bottom` below the row's top.
fn at(row: Rect, (start, end): (f32, f32), (top, bottom): (f32, f32)) -> Rect {
    Rect::from_min_max(
        egui::pos2(row.left() + start * BEAT, row.top() + top),
        egui::pos2(row.left() + end * BEAT, row.top() + bottom),
    )
}

#[test]
fn rows_hold_each_tracks_notes_in_the_songs_colors() {
    let tracks = project();
    let shapes = draw(&tracks, &[], 18.0);
    let melody = row(&shapes, MELODY);
    let names = text(&shapes, "Melody").unwrap();
    assert!(names.right() <= melody.left(), "{names:?} {melody:?}");

    // Rows follow the track order, 60 px apart.
    let audio = row(&shapes, AUDIO_ONLY);
    let kick = row(&shapes, KICK);
    let single = row(&shapes, SINGLE);
    assert_eq!(melody.top() - audio.top(), ROW);
    assert_eq!(kick.top() - melody.top(), 2.0 * ROW);
    assert_eq!(single.top() - kick.top(), ROW);
    assert_eq!(melody.height(), ROW);

    // Melody spans 58..=66, nine rows of 60 / 9 px, from the top.
    let row9 = ROW / 9.0;
    let notes: Vec<Rect> = (rects(&shapes, MELODY).into_iter())
        .filter(|rect| rect.left() >= melody.left())
        .collect();
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert_near(notes[0], at(melody, (0.0, 1.0), (6.0 * row9, 7.0 * row9)));
    assert_near(notes[1], at(melody, (1.0, 2.5), (2.0 * row9, 3.0 * row9)));
    assert_near(notes[2], at(melody, (4.0, 5.0), (4.0 * row9, 5.0 * row9)));
    // The muted clip's note is faint.
    let muted = rects(&shapes, MELODY.gamma_multiply(0.25));
    assert_eq!(muted.len(), 1, "{muted:?}");
    assert_near(muted[0], at(melody, (16.0, 17.0), (2.0 * row9, 3.0 * row9)));

    // A drum's Note On is 2 px dense, the rest faint.
    let heads: Vec<Rect> = (rects(&shapes, KICK).into_iter())
        .filter(|rect| rect.left() >= kick.left())
        .collect();
    let tails = rects(&shapes, KICK.gamma_multiply(0.25));
    assert_eq!(heads.len(), 2, "{heads:?}");
    assert_eq!(tails.len(), 2, "{tails:?}");
    let middle = (2.0 * ROW / 5.0, 3.0 * ROW / 5.0);
    assert_near(heads[0], at(kick, (0.0, 2.0 / BEAT), middle));
    assert_near(tails[0], at(kick, (2.0 / BEAT, 1.0), middle));
    assert_near(heads[1], at(kick, (2.0, 2.0 + 2.0 / BEAT), middle));

    // A named clip leaves 16 px for its name: one note spans 65..=69 in the 44 px below.
    let intro = text(&shapes, "Intro").unwrap();
    assert!((intro.left() - (single.left() + 8.0 * BEAT + 3.0)).abs() < 0.01);
    let one: Vec<Rect> = (rects(&shapes, SINGLE).into_iter())
        .filter(|rect| rect.left() >= single.left())
        .collect();
    let row5 = (ROW - 16.0) / 5.0;
    assert_eq!(one.len(), 1, "{one:?}");
    assert_near(
        one[0],
        at(single, (8.0, 9.0), (16.0 + 2.0 * row5, 16.0 + 3.0 * row5)),
    );

    // The audio clip: a faint ground under its file name.
    let ground = rects(&shapes, AUDIO_ONLY.gamma_multiply(0.25));
    assert_eq!(ground.len(), 1, "{ground:?}");
    assert_near(ground[0], at(audio, (0.0, 8.0), (2.0, ROW - 2.0)));
    assert!(text(&shapes, "vox.wav").is_some());

    // The empty track is gray, in its row; the repeat row above the rows is gray as well.
    let empty: Vec<Rect> = (rects(&shapes, EMPTY).into_iter())
        .filter(|rect| rect.top() > audio.top())
        .collect();
    assert_eq!(empty.len(), 1, "{empty:?}");
    assert_eq!(empty[0].top(), melody.top() + ROW + 2.0);

    // The name column: the label, then the plugins below it.
    let plugins = text(&shapes, "Surge XT → Delay").unwrap();
    assert!(plugins.top() > names.bottom() && plugins.bottom() < melody.bottom());
}

#[test]
fn measure_lines_follow_the_signatures() {
    let tracks = project();
    let signature = |start, numerator, denominator| Signature {
        start,
        numerator,
        denominator,
    };
    // 4/4, then 3/4 from beat 8, then 6/8 from beat 14 (3 beats a measure).
    let signatures = [
        signature(0.0, 4, 4),
        signature(8.0, 3, 4),
        signature(14.0, 6, 8),
    ];
    let shapes = draw(&tracks, &signatures, 18.0);
    let melody = row(&shapes, MELODY);
    let beats: Vec<f32> = (lines(&shapes, MELODY.gamma_multiply(0.3)).into_iter())
        .map(|x| (x - melody.left()) / BEAT)
        .collect();
    assert_eq!(beats, [0.0, 4.0, 8.0, 11.0, 14.0, 17.0]);

    // Without signatures, 4/4.
    let shapes = draw(&tracks, &[], 18.0);
    let beats: Vec<f32> = (lines(&shapes, MELODY.gamma_multiply(0.3)).into_iter())
        .map(|x| (x - melody.left()) / BEAT)
        .collect();
    assert_eq!(beats, [0.0, 4.0, 8.0, 12.0, 16.0]);

    // A 3/4 song.
    let shapes = draw(&tracks, &[signature(0.0, 3, 4)], 18.0);
    let beats: Vec<f32> = (lines(&shapes, MELODY.gamma_multiply(0.3)).into_iter())
        .map(|x| (x - melody.left()) / BEAT)
        .collect();
    assert_eq!(beats, [0.0, 3.0, 6.0, 9.0, 12.0, 15.0, 18.0]);
}

#[test]
fn without_a_timeline_the_pane_draws_its_ground() {
    let shapes = draw(&[], &[], 4.0);
    assert!(!shapes.is_empty());
}
