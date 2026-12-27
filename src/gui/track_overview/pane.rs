//! The Track Overview pane in a headless screen for the tests that use the mouse on it, and
//! how they read it back from what it draws: each track's clip frame gives where its beats
//! fall, its color strip in the name column gives its row, and the minimap's frame gives the
//! span it shows.
use crate::extension::{Extensions, tests::context};
use eframe::egui::{self, Color32, Event, Modifiers, PointerButton, Pos2, Rect, Shape, vec2};
use repl_extension_api::{
    Frame,
    clips::Signature,
    tracks::{Click, Clip, Note, Track, Tracks},
};
use std::cell::Cell;

const OVERVIEW: &str = "builtin/track-overview";
/// The Song's color of place 0 (`pattern_card::color`).
pub(super) const FIRST: Color32 = Color32::from_rgb(0xf9, 0x26, 0x72);
pub(super) const MINIMAP: Color32 = Color32::from_rgb(0x66, 0xd9, 0xef);
const MINIMAP_GROUND: Color32 = Color32::from_gray(28);
const BAR: Color32 = Color32::from_gray(75);
/// The song's length, in beats: every track has one clip over all of it.
pub(super) const END: f64 = 32.0;
pub(super) const TRACKS: usize = 8;

fn project() -> Vec<Track> {
    (0..TRACKS)
        .map(|place| Track {
            id: format!("{place}"),
            label: format!("{place}"),
            plugins: String::new(),
            place: Some(place),
            admitted_to_mix: true,
            clips: vec![Clip {
                start: 0.0,
                end: END,
                muted: false,
                name: String::new(),
                notes: (0..32)
                    .map(|beat| Note {
                        pitch: 60 + (beat % 5) as u8,
                        channel: 0,
                        start: f64::from(beat),
                        end: f64::from(beat) + 0.5,
                    })
                    .collect(),
                audio: None,
            }],
        })
        .collect()
}

/// One or two panes side by side in a screen of `size`, a frame a sixtieth of a second apart,
/// with the transport the test sets and every click the panes told.
pub(super) struct Pane {
    ctx: egui::Context,
    extensions: Extensions,
    pub tracks: Vec<Track>,
    /// The song's end in beats, [`END`] unless a test shortens the song.
    pub end: f64,
    size: egui::Vec2,
    pub two: bool,
    time: f64,
    pub signatures: Vec<Signature>,
    pub playhead: f64,
    pub playing: bool,
    pub repeat: Option<(f64, f64)>,
    pub clicks: Cell<Vec<Click>>,
}

impl Pane {
    pub fn new(size: egui::Vec2) -> Self {
        Self {
            ctx: context(),
            extensions: Extensions::default(),
            tracks: project(),
            end: END,
            size,
            two: false,
            time: 0.0,
            signatures: vec![],
            playhead: 0.0,
            playing: false,
            repeat: None,
            clicks: Cell::default(),
        }
    }

    pub fn step(&mut self, events: Vec<Event>) -> Vec<Shape> {
        self.time += 1.0 / 60.0;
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
                tracks: &self.tracks,
                signatures: &self.signatures,
                end: self.end,
                playhead: self.playhead,
                playing: self.playing,
                repeat: self.repeat,
                tempo: 120.0,
                read_at: std::time::Instant::now(),
                read_playhead: self.playhead,
                clicks: &self.clicks,
            }),
            signal_graph: None,
            voicevox: None,
            buffers: None,
            audio_comparison: None,
        };
        let extensions = &mut self.extensions;
        let two = self.two;
        let output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.time),
                events,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    if !two {
                        return extensions.show(OVERVIEW, ui, &data);
                    }
                    let area = ui.available_rect_before_wrap();
                    let (left, right) = area.split_left_right_at_fraction(0.5);
                    for (index, half) in [left, right].into_iter().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.scope_builder(egui::UiBuilder::new().max_rect(half), |ui| {
                                extensions.show(OVERVIEW, ui, &data)
                            });
                        });
                    }
                });
            },
        );
        let mut shapes = vec![];
        for clipped in &output.shapes {
            super::track_overview_regression::reading::flatten(&clipped.shape, &mut shapes);
        }
        output.drop_without_applying_deltas();
        shapes
    }

    /// Settles the layout: the first frames size the scroll area.
    pub fn settle(&mut self) -> Vec<Shape> {
        self.step(vec![]);
        self.step(vec![])
    }

    pub fn click(&mut self, at: Pos2, button: PointerButton) -> Vec<Shape> {
        self.step(vec![Event::PointerMoved(at)]);
        self.step(vec![press(at, button, true)]);
        self.step(vec![press(at, button, false)]);
        self.settle()
    }

    pub fn drag(&mut self, from: Pos2, to: Pos2) -> Vec<Shape> {
        self.step(vec![Event::PointerMoved(from)]);
        self.step(vec![press(from, PointerButton::Primary, true)]);
        for i in 1..=4 {
            let at = from + (to - from) * (i as f32 / 4.0);
            self.step(vec![Event::PointerMoved(at)]);
        }
        self.step(vec![press(to, PointerButton::Primary, false)]);
        self.settle()
    }

    /// Turns the wheel by `delta` points over `at`, and waits out egui's smoothing.
    pub fn wheel(&mut self, at: Pos2, delta: egui::Vec2) -> Vec<Shape> {
        self.step(vec![Event::PointerMoved(at)]);
        self.step(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }]);
        for _ in 0..60 {
            self.step(vec![]);
        }
        self.settle()
    }
}

fn press(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

pub(super) fn fills(shapes: &[Shape], fill: Color32) -> Vec<Rect> {
    let mut found: Vec<Rect> = (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.left().total_cmp(&b.left()));
    found
}

pub(super) fn strokes(shapes: &[Shape], color: Color32) -> Vec<Rect> {
    let mut found: Vec<Rect> = (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.stroke.color == color && rect.stroke.width > 0.0 => {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.left().total_cmp(&b.left()));
    found
}

/// Where the first pane's beats fall: x of beat 0 and px a beat, from the first track's
/// clip frame over the whole song.
pub(super) fn beats(shapes: &[Shape]) -> (f32, f32) {
    let frame = strokes(shapes, FIRST.gamma_multiply(0.8))[0];
    (frame.left(), frame.width() / END as f32)
}

/// The x of `beat`.
pub(super) fn x_of(shapes: &[Shape], beat: f32) -> f32 {
    let (origin, scale) = beats(shapes);
    origin + beat * scale
}

pub(super) fn beat_at(shapes: &[Shape], x: f32) -> f32 {
    let (origin, scale) = beats(shapes);
    (x - origin) / scale
}

/// The first pane's rows, from the color strips of the name column: each strip is the lane,
/// 2 px inside the row above and below.
pub(super) fn rows(shapes: &[Shape]) -> Vec<Rect> {
    let mut rows: Vec<Rect> = (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.rect.width() == 4.0 && rect.fill.a() == 255 => {
                Some(rect.rect.expand2(vec2(0.0, 2.0)))
            }
            _ => None,
        })
        .collect();
    let left = rows.iter().map(|r| r.left()).fold(f32::INFINITY, f32::min);
    rows.retain(|r| r.left() == left);
    rows.sort_by(|a, b| a.top().total_cmp(&b.top()));
    rows
}

/// The first pane's view of the rows: the first track's lane ground, which spans it.
pub(super) fn viewport(shapes: &[Shape]) -> Rect {
    let row = rows(shapes)[0];
    (fills(shapes, FIRST.gamma_multiply(0.12)).into_iter())
        .filter(|r| r.left() > row.left() + 100.0)
        .max_by(|a, b| a.width().total_cmp(&b.width()))
        .unwrap()
}

/// The top and the left zoom bars of the first pane.
pub(super) fn bars(shapes: &[Shape]) -> (Rect, Rect) {
    let all = fills(shapes, BAR);
    let top = *all.iter().find(|r| r.width() > r.height()).unwrap();
    let left = *all.iter().find(|r| r.height() > r.width()).unwrap();
    (top.expand(2.0), left.expand(2.0))
}

/// The minimap's ground and the frame of what the view shows.
pub(super) fn minimap(shapes: &[Shape]) -> (Rect, Rect) {
    let ground = fills(shapes, MINIMAP_GROUND)[0];
    let shown = strokes(shapes, MINIMAP)[0];
    (ground, shown)
}

/// Within a pixel, which the scroll area may round its offset to.
pub(super) fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.0
}
