//! The look of `builtin/event-list`, with the values cat-smf-editor draws its event list
//! with (its `view/row.rs`, `view/track_pane/event_list.rs` and `view/pitch_keyboard.rs`).
use super::{
    Event, Shape, Transport, click_first, context, event, four_rows, frame, outlined, press, texts,
    with_clips, with_pane,
};
use eframe::egui::{self, Color32, FontFamily, Modifiers, Rect, epaint::TextShape};
use std::cell::Cell;

const BEAT_1: Color32 = Color32::from_rgb(0x66, 0xd9, 0xef);
const BEAT_2: Color32 = Color32::from_rgb(0xf9, 0x26, 0x72);
const NOTE: Color32 = Color32::from_gray(150);
const CAUTION: Color32 = Color32::from_rgb(0xe6, 0xdb, 0x74);

/// What the rows are sized from in the frame drawn.
#[derive(Clone, Copy)]
struct Measured {
    /// `max(Body height + 2, interact height)`.
    height: f32,
    char_width: f32,
    text: Color32,
    panel: Rect,
}

impl Default for Measured {
    fn default() -> Self {
        Self {
            height: 0.0,
            char_width: 0.0,
            text: Color32::TRANSPARENT,
            panel: Rect::NOTHING,
        }
    }
}

fn measure(ui: &egui::Ui) -> Measured {
    let monospace = egui::TextStyle::Monospace.resolve(ui.style());
    let body = ui.text_style_height(&egui::TextStyle::Body) + 2.0;
    Measured {
        height: body.max(ui.spacing().interact_size.y),
        char_width: ui
            .ctx()
            .fonts_mut(|fonts| fonts.glyph_width(&monospace, '0')),
        text: ui.visuals().text_color(),
        panel: ui.max_rect(),
    }
}

/// The texts drawn as `wanted`, top to bottom.
fn found<'a>(shapes: &'a [Shape], wanted: &str) -> Vec<&'a TextShape> {
    let mut found: Vec<_> = (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == wanted => Some(text),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.pos.y.total_cmp(&b.pos.y));
    found
}

fn one<'a>(shapes: &'a [Shape], wanted: &str) -> &'a TextShape {
    match found(shapes, wanted)[..] {
        [text] => text,
        ref all => panic!("{wanted} is drawn {} times", all.len()),
    }
}

/// The color of part `section` of `text`.
fn color(text: &TextShape, section: usize) -> Color32 {
    text.galley.job.sections[section].format.color
}

fn family(text: &TextShape) -> FontFamily {
    text.galley.job.sections[0].format.font_id.family.clone()
}

/// The rectangles filled with `fill`.
fn filled(shapes: &[Shape], fill: Color32) -> Vec<Rect> {
    let rect = |shape: &Shape| match shape {
        Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
        _ => None,
    };
    shapes.iter().filter_map(rect).collect()
}

/// The lines in `color` as their two points and width.
fn lines(shapes: &[Shape], color: Color32) -> Vec<([egui::Pos2; 2], f32)> {
    let line = |shape: &Shape| match shape {
        Shape::LineSegment { points, stroke } if stroke.color == color => {
            Some((*points, stroke.width))
        }
        _ => None,
    };
    shapes.iter().filter_map(line).collect()
}

/// Rows are `max(Body height + 2, interact height)` high, 1 apart; Notes mode's columns are
/// MBT (at least 90), Note 90, Duration 70 and Velocity 50, 4 apart, with MBT in monospace
/// and the rest in the Body font; Raw mode's columns are as many characters as their longest
/// text, half a character apart, all monospace, and has no rows for beats without events.
#[test]
fn rows_and_columns_have_cat_smf_editor_sizes() {
    with_pane(Some(0), &Cell::default(), |extensions, draw| {
        let ctx = context();
        let measured = Cell::new(Measured::default());
        let mut one_frame = |events| {
            frame(&ctx, 0.0, events, |ui| {
                measured.set(measure(ui));
                draw(ui, extensions)
            })
        };
        click_first(&mut one_frame);
        let notes = one_frame(vec![]);
        let size = measured.get();
        let rows = found(&notes, "1:1:0");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].pos.y - rows[0].pos.y, size.height + 1.0);
        let x = |name: &str| one(&notes, name).pos.x;
        assert_eq!(x("MBT"), rows[0].pos.x);
        assert_eq!(x("Note") - x("MBT"), 90.0 + 4.0);
        assert_eq!(x("Duration") - x("Note"), 90.0 + 4.0);
        assert_eq!(x("Velocity") - x("Duration"), 70.0 + 4.0);
        assert_eq!(family(rows[0]), FontFamily::Monospace);
        assert_eq!(family(one(&notes, "G4")), FontFamily::Proportional);
        assert_eq!(family(one(&notes, "Note")), FontFamily::Proportional);
        press(&mut one_frame, egui::Key::V, Modifiers::NONE);
        let raw = one_frame(vec![]);
        let x = |name: &str| one(&raw, name).pos.x - one(&raw, "Event").pos.x;
        let at = |chars: f32| chars * size.char_width;
        // Event 1, Delta 4 (3360), Tick 4, MBT 5, Raw 23 (8 bytes), Note 4 characters.
        assert_eq!(x("Delta"), at(1.5));
        assert_eq!(x("Tick"), at(6.0));
        assert_eq!(x("MBT"), at(10.5));
        assert_eq!(x("Raw"), at(16.0));
        assert_eq!(x("Note"), at(39.5));
        assert_eq!(x("Duration"), at(44.0));
        assert_eq!(x("Velocity"), at(48.5));
        assert_eq!(family(one(&raw, "G4")), FontFamily::Monospace);
        assert!(!texts(&raw).iter().any(|text| text == "1:2"));
    });
}

/// No row is filled by its beat. MBT is `measure:beat:tick` from 1, each part right-aligned
/// to its longest; only its beat number is colored: in the beat's color on the row with the
/// beat's line, dimmed (RGB × 0.55) on a later row at its tick, and not on the others.
#[test]
fn only_the_beat_number_is_colored() {
    let on = |key: u32| [0x4090_0000 | key << 8, 0xC800_0000];
    let events = [
        event(0.0, 0, &on(60), Some(0.5)),
        event(0.0, 0, &on(64), Some(0.5)),
        event(0.5, 240, &on(62), Some(0.5)),
    ];
    with_clips(
        &events,
        Some(0),
        &Cell::default(),
        &Transport::default(),
        |extensions, draw| {
            let ctx = context();
            let measured = Cell::new(Measured::default());
            let mut one_frame = |events| {
                frame(&ctx, 0.0, events, |ui| {
                    measured.set(measure(ui));
                    draw(ui, extensions)
                })
            };
            one_frame(vec![]);
            let shapes = one_frame(vec![]);
            let plain = measured.get().text;
            let heads = found(&shapes, "1:1:  0");
            assert_eq!(heads.len(), 2);
            let later = one(&shapes, "1:1:240");
            let dim = |channel: u8| (f32::from(channel) * 0.55) as u8;
            let dimmed = Color32::from_rgb(dim(BEAT_1.r()), dim(BEAT_1.g()), dim(BEAT_1.b()));
            assert_eq!(color(heads[0], 1), BEAT_1);
            assert_eq!(color(heads[1], 1), dimmed);
            let sections = &later.galley.job.sections;
            assert!(sections.iter().all(|section| section.format.color == plain));
            assert_eq!([color(heads[0], 0), color(heads[0], 2)], [plain, plain]);
            for beat in [BEAT_1, BEAT_2] {
                assert!(filled(&shapes, beat.gamma_multiply(0.14)).is_empty());
            }
        },
    );
}

/// The cursor's row is not filled: it has a 1 wide light blue outline and light blue text,
/// but MBT keeps its colors and Note its gray. The playing row has a 2.5 wide light green
/// line at its bottom and a 4 wide one 2 right of its left.
#[test]
fn cursor_and_playing_rows_are_marked_with_lines() {
    let transport = Transport {
        playing: true,
        ..Transport::default()
    };
    with_clips(
        &four_rows(),
        Some(0),
        &Cell::default(),
        &transport,
        |extensions, draw| {
            let ctx = context();
            let mut one_frame = |events| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
            click_first(&mut one_frame);
            let shapes = one_frame(vec![]);
            let cursor = outlined(&shapes);
            assert_eq!(cursor.len(), 1, "{cursor:?}");
            assert!(filled(&shapes, Color32::from_rgb(0x3a, 0x5f, 0xcd)).is_empty());
            let c4 = one(&shapes, "C4");
            assert!(cursor[0].contains(c4.pos + egui::vec2(1.0, 1.0)));
            assert_eq!(color(c4, 0), NOTE);
            assert_eq!(color(found(&shapes, "100")[0], 0), Color32::LIGHT_BLUE);
            assert_eq!(color(found(&shapes, "1:1:0")[0], 1), BEAT_1);
            // The playhead at beat 0 is in E4's row, the last at beat 0.
            let e4 = one(&shapes, "E4");
            let green = lines(&shapes, Color32::LIGHT_GREEN);
            let bottom = (green.iter())
                .find(|(points, _)| points[0].y == points[1].y)
                .expect("a line under the playing row");
            let left = (green.iter())
                .find(|(points, _)| points[0].x == points[1].x)
                .expect("a line left of the playing row");
            assert_eq!(bottom.1, 2.5);
            assert_eq!(left.1, 4.0);
            assert!(bottom.0[0].y > e4.pos.y && bottom.0[0].y - e4.pos.y < 20.0);
            assert_eq!(left.0[0].x, cursor[0].left() + 2.0);
            assert!((left.0[0].y..=left.0[1].y).contains(&(e4.pos.y + 2.0)));
        },
    );
}

/// The rows selected are covered by cyan at alpha 45; the repeat by `#66d9ef` × 0.18, with
/// a 1 wide line and the letter `A` at its start and `B` at its end.
#[test]
fn selection_and_repeat_lie_over_the_rows() {
    let repeat = Color32::from_rgb(0x66, 0xd9, 0xef);
    let transport = Transport {
        repeat: Some((0.0, 7.0)),
        ..Transport::default()
    };
    with_clips(
        &four_rows(),
        Some(0),
        &Cell::default(),
        &transport,
        |extensions, draw| {
            let ctx = context();
            let mut one_frame = |events| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
            click_first(&mut one_frame);
            press(&mut one_frame, egui::Key::S, Modifiers::NONE);
            press(&mut one_frame, egui::Key::J, Modifiers::NONE);
            let shapes = one_frame(vec![]);
            let selected = filled(&shapes, Color32::from_rgba_unmultiplied(102, 217, 239, 45));
            assert_eq!(selected.len(), 1, "{selected:?}");
            let rows = found(&shapes, "1:1:0");
            assert!(selected[0].contains(rows[0].pos + egui::vec2(1.0, 1.0)));
            assert!(selected[0].contains(rows[1].pos + egui::vec2(1.0, 1.0)));
            assert_eq!(filled(&shapes, repeat.gamma_multiply(0.18)).len(), 1);
            let marks: Vec<_> = (lines(&shapes, repeat).into_iter())
                .filter(|(points, width)| points[0].y == points[1].y && *width == 1.0)
                .collect();
            assert_eq!(marks.len(), 2, "{marks:?}");
            // B is at the top of G4's row, the row sounding at beat 7.
            let b = one(&shapes, "B");
            assert_eq!(color(b, 0), repeat);
            assert_eq!(color(one(&shapes, "A"), 0), repeat);
            assert!(one(&shapes, "G4").pos.y >= b.pos.y - 1.0);
        },
    );
}

/// In Notes mode the last row at a tick has a keyboard behind it over the track's lowest to
/// highest key: the keys of the note-ons at the tick lit in the note color × 0.35, the
/// black keys black, and the cursor's key outlined; Raw mode has none.
#[test]
fn note_rows_have_a_keyboard_behind_them() {
    let outline = Color32::from_rgb(0x27, 0x28, 0x22);
    with_pane(Some(0), &Cell::default(), |extensions, draw| {
        let ctx = context();
        let mut one_frame = |events| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one_frame);
        let shapes = one_frame(vec![]);
        // C4 and E4 on E4's row, G4 on its own: 60 to 67 has 3 black keys.
        let lit = filled(&shapes, NOTE.gamma_multiply(0.35));
        assert_eq!(lit.len(), 3, "{lit:?}");
        assert_eq!(filled(&shapes, Color32::BLACK).len(), 6);
        let e4 = one(&shapes, "E4");
        let on_e4 = |rect: &&Rect| rect.y_range().contains(e4.pos.y + 4.0);
        assert_eq!(lit.iter().filter(on_e4).count(), 2);
        assert!(
            lit.iter()
                .all(|rect| rect.left() >= 0.0 && rect.right() <= 520.0)
        );
        let cursor_key = (shapes.iter()).filter(|shape| {
            matches!(shape, Shape::Rect(rect) if rect.stroke.color == outline && rect.stroke.width == 2.0)
        });
        assert_eq!(cursor_key.count(), 1);
        press(&mut one_frame, egui::Key::V, Modifiers::NONE);
        assert!(filled(&one_frame(vec![]), NOTE.gamma_multiply(0.35)).is_empty());
    });
}

/// A note still sounding at the next note-on has its Duration in `#e6db74`; when every
/// note-on has the same velocity, only the first shows it.
#[test]
fn overlaps_and_one_velocity() {
    let on = |key: u32| [0x4090_0000 | key << 8, 0xC800_0000];
    let events = [
        event(0.0, 0, &on(60), Some(2.0)),
        event(1.0, 480, &on(62), Some(0.5)),
    ];
    with_clips(
        &events,
        Some(0),
        &Cell::default(),
        &Transport::default(),
        |extensions, draw| {
            let ctx = context();
            let mut one_frame = |events| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
            one_frame(vec![]);
            let shapes = one_frame(vec![]);
            assert_eq!(color(one(&shapes, "960"), 0), CAUTION);
            assert_ne!(color(one(&shapes, "240"), 0), CAUTION);
            assert_eq!(found(&shapes, "100").len(), 1);
            assert_eq!(color(one(&shapes, "D4"), 0), NOTE);
        },
    );
}

/// Beats 0 to 63 with a note each.
fn many_rows() -> Vec<Event> {
    let on = [0x4090_3C00, 0xC800_0000];
    (0..64)
        .map(|beat| event(f64::from(beat), beat as u64 * 480, &on, Some(0.5)))
        .collect()
}

/// The middle of the rows' viewport: below the header row and 1 of spacing, to the panel's
/// bottom.
fn middle(size: Measured) -> f32 {
    (size.panel.top() + size.height + 1.0 + size.panel.bottom()) / 2.0
}

/// Moving the cursor puts its row in the vertical middle of the rows, and so does playing
/// the playing row's.
#[test]
fn cursor_and_playing_rows_are_kept_in_the_middle() {
    let events = many_rows();
    let measured = Cell::new(Measured::default());
    with_clips(
        &events,
        Some(0),
        &Cell::default(),
        &Transport::default(),
        |extensions, draw| {
            let ctx = context();
            let mut one_frame = |events| {
                frame(&ctx, 0.0, events, |ui| {
                    measured.set(measure(ui));
                    draw(ui, extensions)
                })
            };
            click_first(&mut one_frame);
            for _ in 0..3 {
                press(&mut one_frame, egui::Key::PageDown, Modifiers::NONE);
            }
            let cursor = outlined(&one_frame(vec![]));
            assert_eq!(cursor.len(), 1);
            let off = cursor[0].center().y - middle(measured.get());
            assert!(off.abs() <= 1.0, "{off}");
        },
    );
    let transport = Transport {
        playing: true,
        playhead: 30.0,
        ..Transport::default()
    };
    with_clips(
        &events,
        Some(0),
        &Cell::default(),
        &transport,
        |extensions, draw| {
            let ctx = context();
            let mut one_frame = || {
                frame(&ctx, 0.0, vec![], |ui| {
                    measured.set(measure(ui));
                    draw(ui, extensions)
                })
            };
            one_frame();
            let shapes = one_frame();
            let size = measured.get();
            let bottom = (lines(&shapes, Color32::LIGHT_GREEN).into_iter())
                .find(|(points, _)| points[0].y == points[1].y)
                .expect("a line under the playing row");
            let off = bottom.0[0].y - size.height / 2.0 - middle(size);
            assert!(off.abs() <= 1.0, "{off}");
        },
    );
}
