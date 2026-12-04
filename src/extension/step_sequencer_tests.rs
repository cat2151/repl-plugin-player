//! `builtin/step-sequencer` drawn headless through the app's loader: what the grid shows of
//! the app's values, and the actions the mouse gives. The S numbers are the rows of the step
//! sequencer spec; the constants are cat-smf-editor's melody grid.
use super::context;
use crate::extension::Extensions;
use eframe::egui::{
    self, epaint::Shape, vec2, Color32, Event, Modifiers, PointerButton, Pos2, Rect, Stroke,
};
use repl_extension_api::{
    clips::Track,
    step_sequencer::{Action, Cell as Kind, Gesture, Grid, Keys, Row, RowSet, StepSequencerPane},
    Frame,
};
use std::cell::Cell;

#[path = "step_sequencer_input_tests.rs"]
mod input;

const NAME: &str = "builtin/step-sequencer";
const LABEL: f32 = 44.0;
const HEADER: f32 = 24.0;
const CELL: egui::Vec2 = vec2(22.0, 18.0);
const GAP: f32 = 3.0;
const NOTE: Color32 = Color32::from_rgb(166, 226, 46);
const OFF_GRID: Color32 = Color32::from_rgb(230, 150, 60);
const ORANGE: Color32 = Color32::from_rgb(0xfd, 0x97, 0x1f);
const KEYS: Keys = Keys {
    previous: "PageUp",
    next: "PageDown",
    first: "[ / ]",
    last: "Shift+[ / Shift+]",
    looping: "R",
    solo: "S",
    rows: "/",
};

fn x(step: usize) -> f32 {
    LABEL + step as f32 * CELL.x + (step / 4 + 1) as f32 * GAP
}

fn row(pitch: u8, cells: &[(usize, Kind)], outside: &[usize], ends: &[usize]) -> Row {
    let mut row = Row {
        pitch,
        label: ::step_sequencer::name(pitch),
        black: ::step_sequencer::black(pitch),
        cells: vec![Kind::Empty; 16],
        outside: vec![false; 16],
        ends: vec![false; 16],
    };
    for &(step, kind) in cells {
        row.cells[step] = kind;
    }
    for &step in outside {
        row.outside[step] = true;
    }
    for &step in ends {
        row.ends[step] = true;
    }
    row
}

/// C5 (empty, step 9 outside the harmony), A#4, G4 off the grid over steps 5 and 6, E4 over
/// steps 1 to 3, D4 and C4; the cursor on D4 step 4, step 10 playing.
fn grid() -> Grid {
    let head = |aligned| Kind::Head { aligned };
    let more = |aligned| Kind::Continuation { aligned };
    Grid {
        rows: vec![
            row(72, &[], &[8], &[]),
            row(70, &[], &[], &[]),
            row(67, &[(4, head(false)), (5, more(false))], &[], &[5]),
            row(
                64,
                &[(0, head(true)), (1, more(true)), (2, more(true))],
                &[],
                &[2],
            ),
            row(62, &[], &[], &[]),
            row(60, &[], &[], &[]),
        ],
        steps: 16,
        tonic: 0,
        cursor: (62, 3),
        playing: Some(9),
        spread: Some((2, 3)),
    }
}

/// The app's side of one pane: its values and the cells it shares with the DLL.
struct Pane {
    grid: Option<Grid>,
    error: Option<&'static str>,
    looping: bool,
    zoom: f32,
    focus: egui::Id,
    tracks: Vec<Track>,
    selected: Cell<Option<usize>>,
    gesture: Cell<Option<Gesture>>,
    actions: Cell<Vec<Action>>,
    extensions: Extensions,
    /// The empty cell's fill and the strong text color, as the drawn style has them.
    empty: Color32,
    strong: Color32,
    /// The time of the last frame; egui's wheel smoothing needs it never to go back.
    clock: f64,
}

impl Pane {
    fn new(grid: Grid) -> Self {
        Self {
            grid: Some(grid),
            error: None,
            looping: false,
            zoom: 1.0,
            focus: egui::Id::unique("step-sequencer-test"),
            tracks: vec![Track {
                track_id: "t".into(),
                label: "Track 0".into(),
            }],
            selected: Cell::new(Some(0)),
            gesture: Cell::default(),
            actions: Cell::default(),
            extensions: Extensions::default(),
            empty: Color32::TRANSPARENT,
            strong: Color32::TRANSPARENT,
            clock: 0.0,
        }
    }

    fn actions(&self) -> Vec<Action> {
        self.actions.take()
    }

    /// One frame 50 ms after the last.
    fn step(&mut self, ctx: &egui::Context, events: Vec<Event>) -> Vec<Shape> {
        let time = self.clock + 0.05;
        self.run(ctx, time, events).0
    }

    /// One frame at `time`; the shapes and what the platform was told.
    fn run(
        &mut self,
        ctx: &egui::Context,
        time: f64,
        events: Vec<Event>,
    ) -> (Vec<Shape>, egui::PlatformOutput) {
        assert!(time >= self.clock, "{time} after {}", self.clock);
        self.clock = time;
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    self.empty = ui.visuals().widgets.inactive.bg_fill;
                    self.strong = ui.visuals().strong_text_color();
                    let data = Frame {
                        step_sequencer: Some(StepSequencerPane {
                            tracks: &self.tracks,
                            selected: &self.selected,
                            grid: self.grid.as_ref(),
                            measure: 2,
                            first: 2,
                            last: 3,
                            looping: self.looping,
                            solo: true,
                            rows: RowSet::Chord,
                            zoom: self.zoom,
                            error: self.error,
                            focus: self.focus,
                            keys: &KEYS,
                            gesture: &self.gesture,
                            actions: &self.actions,
                        }),
                        active_notes: &[],
                        range: None,
                        language: "en",
                        audio: None,
                        audio_comparison: None,
                        clips: None,
                        track_pitches: &[],
                        signal_graph: None,
                        voicevox: None,
                    };
                    self.extensions.show(NAME, ui, &data);
                });
            },
        );
        let mut shapes = vec![];
        fn flatten(shape: Shape, out: &mut Vec<Shape>) {
            match shape {
                Shape::Vec(inner) => inner.into_iter().for_each(|s| flatten(s, out)),
                other => out.push(other),
            }
        }
        for clipped in output.shapes.clone() {
            flatten(clipped.shape, &mut shapes);
        }
        let platform = output.platform_output.clone();
        output.drop_without_applying_deltas();
        (shapes, platform)
    }

    fn draw(&mut self, ctx: &egui::Context) -> Vec<Shape> {
        self.step(ctx, vec![])
    }
}

fn text_rect(shapes: &[Shape], needle: &str) -> Option<Rect> {
    shapes.iter().find_map(|shape| match shape {
        Shape::Text(text) if text.galley.text() == needle => {
            Some(Rect::from_min_size(text.pos, text.galley.size()))
        }
        _ => None,
    })
}

fn texts(shapes: &[Shape]) -> Vec<String> {
    let text = |shape: &Shape| match shape {
        Shape::Text(text) => Some(text.galley.text().to_owned()),
        _ => None,
    };
    shapes.iter().filter_map(text).collect()
}

/// The grid's top left, from the header of step 1.
fn origin(shapes: &[Shape]) -> Pos2 {
    let one = text_rect(shapes, "1").expect("step 1's header");
    one.center() - vec2(x(0) + CELL.x / 2.0, HEADER / 2.0)
}

/// The center of the cell of `row` and `step`.
fn cell(origin: Pos2, row: usize, step: usize, row_h: f32) -> Pos2 {
    origin + vec2(x(step) + CELL.x / 2.0, HEADER + (row as f32 + 0.5) * row_h)
}

fn fills(shapes: &[Shape], fill: Color32) -> Vec<Rect> {
    let mut found: Vec<Rect> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.left().total_cmp(&b.left()));
    found
}

fn lines(shapes: &[Shape], stroke: Stroke) -> Vec<[Pos2; 2]> {
    let lines = shapes.iter().filter_map(|shape| match shape {
        Shape::LineSegment { points, stroke: s } if *s == stroke => Some(*points),
        _ => None,
    });
    lines.collect()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.6
}

#[test]
fn s45_s46_s15_s17_bands_colors_and_darkened_cells() {
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    let at = origin(&shapes);
    // S45: E4's three cells are one unbroken band, its head marked by a dark line.
    let band = fills(&shapes, NOTE);
    assert_eq!(band.len(), 3, "{band:?}");
    assert!(near(band[0].left(), at.x + x(0) + 1.0));
    assert!(near(band[1].left(), band[0].right()) && near(band[2].left(), band[1].right()));
    assert!(near(band[2].right(), at.x + x(2) + CELL.x - 1.0));
    let head = lines(&shapes, Stroke::new(2.0, Color32::from_gray(16)));
    assert_eq!(head.len(), 2, "{head:?}");
    assert!(head
        .iter()
        .any(|[a, b]| near(a.x, band[0].left()) && a.x == b.x));
    // S46: G4 is off the grid.
    assert_eq!(fills(&shapes, OFF_GRID).len(), 2);
    // S15: an empty cell outside its step's harmony is darker.
    let outside = fills(&shapes, pane.empty.lerp_to_gamma(Color32::BLACK, 0.6));
    assert_eq!(outside.len(), 1, "{outside:?}");
    assert!(near(outside[0].left(), at.x + x(8) + 1.0));
    // S17: A#4's label and its 16 empty cells are darker.
    let black = fills(&shapes, pane.empty.lerp_to_gamma(Color32::BLACK, 0.35));
    assert_eq!(black.len(), 17, "{black:?}");
    let a_sharp = text_rect(&shapes, "A#4").unwrap();
    assert!(black[0].contains(a_sharp.center()));
}

#[test]
fn s02_s03_s18_s04_beats_headers_octave_lines_and_the_playing_step() {
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    let at = origin(&shapes);
    // S03: each column is headed by its step number.
    let texts = texts(&shapes);
    for step in 1..=12 {
        assert!(texts.contains(&step.to_string()), "{step} in {texts:?}");
    }
    // S02: a 2 px line left of every fourth column, in the gap that opens there.
    let beats = lines(&shapes, Stroke::new(2.0, Color32::from_gray(150)));
    let xs: Vec<f32> = beats.iter().map(|[a, _]| a.x).collect();
    assert_eq!(beats.len(), 4, "{beats:?}");
    for (line, step) in xs.iter().zip([0, 4, 8, 12]) {
        assert!(near(*line, at.x + x(step) - GAP / 2.0), "{xs:?}");
    }
    let row = fills(&shapes, pane.empty);
    let c5: Vec<_> = row
        .iter()
        .filter(|r| near(r.top(), at.y + HEADER + 1.0))
        .collect();
    // The label, then a cell per step but the outside one.
    assert!(near(c5[5].left() - c5[4].right(), 2.0 + GAP), "{c5:?}");
    assert!(near(c5[4].left() - c5[3].right(), 2.0));
    // S18: the tonic's rows (C5 and C4) have a line along their floor across the grid.
    let floors = lines(&shapes, Stroke::new(1.5, pane.strong));
    let ys: Vec<f32> = floors.iter().map(|[a, _]| a.y).collect();
    assert_eq!(ys.len(), 2, "{floors:?}");
    assert!(near(ys[0], at.y + HEADER + CELL.y - 0.5));
    assert!(near(ys[1], at.y + HEADER + 6.0 * CELL.y - 0.5));
    // S04: one line through the middle of the playing step, not a frame.
    let playing = lines(&shapes, Stroke::new(2.0, ORANGE));
    assert_eq!(playing.len(), 1, "{playing:?}");
    assert!(near(playing[0][0].x, at.x + x(9) + CELL.x / 2.0));
}

#[test]
fn s48_the_cursor_frame_blinks_only_with_focus() {
    let strokes = |shapes: &[Shape]| -> Vec<(Rect, Stroke)> {
        let framed = shapes.iter().filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.stroke.width > 0.0 => Some((rect.rect, rect.stroke)),
            _ => None,
        });
        framed.collect()
    };
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    let at = origin(&shapes);
    let target = Rect::from_center_size(cell(at, 4, 3, CELL.y), CELL - vec2(2.0, 2.0));
    let frames: Vec<_> = strokes(&shapes)
        .into_iter()
        .filter(|(rect, _)| rect.center().distance(target.center()) < 1.0)
        .collect();
    assert_eq!(frames, [(target, Stroke::new(2.0, ORANGE))]);

    ctx.memory_mut(|memory| memory.request_focus(pane.focus));
    let mut blink = |time| {
        let (shapes, _) = pane.run(&ctx, time, vec![]);
        let mut frames: Vec<_> = strokes(&shapes)
            .into_iter()
            .filter(|(rect, _)| rect.center().distance(target.center()) < 1.0)
            .map(|(_, stroke)| stroke)
            .collect();
        frames.sort_by(|a, b| b.width.total_cmp(&a.width));
        frames
    };
    let start = blink(7.0);
    assert_eq!(
        start,
        [
            Stroke::new(3.0, ORANGE),
            Stroke::new(1.0, Color32::from_gray(24))
        ]
    );
    // Half of the 0.7 s period later the frame is white.
    let half = blink(7.35);
    assert_eq!(half[0].width, 3.0);
    assert!(
        half[0].color.to_array()[..3].iter().all(|&c| c >= 250),
        "{half:?}"
    );
}

#[test]
fn s4b_s4a_toolbar_with_key_hovers_and_the_error_below() {
    let ctx = context();
    let mut pane = Pane::new(grid());
    pane.error = Some("Measure 5 is outside the clip");
    pane.draw(&ctx);
    let shapes = pane.draw(&ctx);
    let texts = texts(&shapes);
    for item in [
        "Track 0",
        "◀",
        "2",
        "▶",
        "A",
        "meas. 2",
        "B",
        "meas. 3",
        "Loop",
        "Solo",
        "Chromatic",
        "Scale",
        "Penta",
        "Chord",
    ] {
        assert!(texts.iter().any(|t| t == item), "{item} in {texts:?}");
    }
    let error = shapes.iter().find_map(|shape| match shape {
        Shape::Text(text) if text.galley.text() == "Measure 5 is outside the clip" => {
            Some((text.pos.y, text.galley.job.sections[0].format.color))
        }
        _ => None,
    });
    let (y, color) = error.expect("the error is drawn");
    assert_eq!(color, Color32::LIGHT_RED);
    // Below the grid's six rows.
    assert!(y >= origin(&shapes).y + HEADER + 6.0 * CELL.y, "{y}");

    // Solo answers only while it is enabled, with Loop on.
    pane.looping = true;
    for (item, hint) in [
        ("◀", "PageUp"),
        ("▶", "PageDown"),
        ("meas. 2", "[ / ]"),
        ("meas. 3", "Shift+[ / Shift+]"),
        ("Loop", "R"),
        ("Solo", "S"),
        ("Penta", "/"),
    ] {
        let at = text_rect(&shapes, item).unwrap().center();
        pane.step(&ctx, vec![Event::PointerMoved(at)]);
        let tips = self::texts(&pane.step(&ctx, vec![]));
        assert!(tips.iter().any(|t| t == hint), "{item}: {hint} in {tips:?}");
        pane.step(&ctx, vec![Event::PointerGone]);
    }
}

fn press(at: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}
