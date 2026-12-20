//! The Notes and Raw modes of `builtin/event-list` and the lines between measures and beats.
use super::{Event, Shape, click_first, context, frame, press, texts, with_events, with_pane};
use eframe::egui::{self, Color32, Modifiers};
use std::cell::Cell;

/// The x of each header in `names` drawn in `shapes`, in x order.
fn headers(shapes: &[Shape], names: &[&str]) -> Vec<String> {
    let mut found: Vec<(f32, String)> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text(text) if names.contains(&text.galley.text()) => {
                Some((text.pos.x, text.galley.text().to_owned()))
            }
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, name)| name).collect()
}

/// The color of each beat of a measure, as cat-smf-editor's `beat_color`.
const BEAT_COLORS: [Color32; 4] = [
    Color32::from_rgb(0x66, 0xd9, 0xef),
    Color32::from_rgb(0xf9, 0x26, 0x72),
    Color32::from_rgb(0xfd, 0x97, 0x1f),
    Color32::from_rgb(0xa6, 0xe2, 0x2e),
];

const ALL: [&str; 8] = [
    "Event", "Delta", "Tick", "MBT", "Raw", "Note", "Duration", "Velocity",
];

/// Notes mode shows `MBT` `Note` `Duration` `Velocity`; `v` switches to Raw mode with
/// cat-smf-editor's columns and the UMP's bytes, and `v` again back.
#[test]
fn v_switches_between_notes_and_raw_columns() {
    with_pane(Some(0), &Cell::default(), |extensions, draw| {
        let ctx = context();
        let mut one = |events| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        let notes = one(vec![]);
        assert_eq!(
            headers(&notes, &ALL),
            ["MBT", "Note", "Duration", "Velocity"]
        );
        assert!(
            !texts(&notes)
                .iter()
                .any(|text| text == "40 90 3C 00 C8 00 00 00")
        );
        press(&mut one, egui::Key::V, Modifiers::NONE);
        let raw = one(vec![]);
        assert_eq!(headers(&raw, &ALL), ALL);
        assert!(
            texts(&raw)
                .iter()
                .any(|text| text == "40 90 3C 00 C8 00 00 00")
        );
        press(&mut one, egui::Key::V, Modifiers::NONE);
        assert_eq!(
            headers(&one(vec![]), &ALL),
            ["MBT", "Note", "Duration", "Velocity"]
        );
    });
}

/// The rows drawn: one MBT text per row.
fn rows(shapes: &[Shape]) -> usize {
    let mbt = |text: &String| {
        let parts: Vec<_> = text.split(':').collect();
        parts.len() == 3 && parts.iter().all(|part| part.trim().parse::<u32>().is_ok())
    };
    texts(shapes).iter().filter(|text| mbt(text)).count()
}

/// Rows: CC7, C4 on, C4 off, D4 on, D4 off (paired), and a note-off with no note-on. Notes
/// mode leaves out the paired note-offs; the cursor on one moves to the row before it.
#[test]
fn notes_mode_has_no_paired_note_off_rows() {
    let on = |key: u32| [0x4090_0000 | key << 8, 0xC800_0000];
    let off = |key: u32| [0x4080_0000 | key << 8, 0];
    let at = |tick: u64, words: &[u32], off: Option<usize>| Event {
        beat: tick as f64 / 480.0,
        tick: Some(tick),
        words: words.to_vec(),
        length: off.map(|_| 0.5),
        off,
    };
    let events = [
        at(0, &[0x40B0_0700, 0xC800_0000], None),
        at(0, &on(60), Some(2)),
        at(240, &off(60), None),
        at(480, &on(62), Some(4)),
        at(720, &off(62), None),
        at(960, &off(64), None),
    ];
    with_events(&events, Some(0), &Cell::default(), |extensions, draw| {
        let ctx = context();
        let mut one = |events| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        let notes = one(vec![]);
        assert_eq!(rows(&notes), 4, "{:?}", texts(&notes));
        // The unpaired note-off and the CC show their message in the Note column.
        let shown = texts(&notes);
        assert!(shown.iter().any(|text| text == "Note Off E4"), "{shown:?}");
        assert!(shown.iter().any(|text| text == "Volume 100"), "{shown:?}");
        press(&mut one, egui::Key::V, Modifiers::NONE);
        assert_eq!(rows(&one(vec![])), 6);
        // On C4's note-off in Raw mode, back in Notes mode the cursor is on C4's note-on:
        // `j` goes on to D4's note-on.
        press(&mut one, egui::Key::J, Modifiers::NONE);
        press(&mut one, egui::Key::J, Modifiers::NONE);
        press(&mut one, egui::Key::V, Modifiers::NONE);
        press(&mut one, egui::Key::J, Modifiers::NONE);
        press(&mut one, egui::Key::V, Modifiers::NONE);
        let raw = one(vec![]);
        let cursor = super::outlined(&raw);
        let d4 = (raw.iter())
            .find_map(|shape| match shape {
                Shape::Text(text) if text.galley.text() == "D4" => Some(text.pos),
                _ => None,
            })
            .expect("D4 is drawn");
        assert_eq!(cursor.len(), 1, "{cursor:?}");
        assert!(
            cursor[0].y_range().contains(d4.y + 2.0),
            "{cursor:?} {d4:?}"
        );
    });
}

/// Rows: C4 on and off, then the NOOP that keeps the clip one measure long. Notes mode has
/// no row for the NOOP and no beat row after the measure; Raw mode shows it.
#[test]
fn notes_mode_has_no_row_for_a_closing_noop() {
    let at = |tick: u64, words: &[u32], off: Option<usize>| Event {
        beat: tick as f64 / 480.0,
        tick: Some(tick),
        words: words.to_vec(),
        length: off.map(|_| 0.5),
        off,
    };
    let events = [
        at(0, &[0x4090_3C00, 0xC800_0000], Some(1)),
        at(240, &[0x4080_3C00, 0], None),
        at(1920, &[0], None),
    ];
    with_events(&events, Some(0), &Cell::default(), |extensions, draw| {
        let ctx = context();
        let mut one = |events| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        let notes = one(vec![]);
        // C4, then the beat rows 1:2 to 1:4.
        let shown = &texts(&notes)[4..];
        assert_eq!(shown, ["1:1:  0", "C4", "240", "100", "1:2", "1:3", "1:4"]);
        press(&mut one, egui::Key::V, Modifiers::NONE);
        assert_eq!(rows(&one(vec![])), 3);
    });
}

/// Rows: CC1 three times, C4 on and off, CC1 then CC7. Notes mode folds each run of CCs
/// into one row; `d` on a folded row removes every CC folded into it, and `m` moves them all.
/// Raw mode shows each.
#[test]
fn notes_mode_folds_runs_of_other_events() {
    let cc = |index: u32, value: u32| [0x40B0_0000 | index << 8, value << 25];
    let at = |tick: u64, words: &[u32], off: Option<usize>| Event {
        beat: tick as f64 / 480.0,
        tick: Some(tick),
        words: words.to_vec(),
        length: off.map(|_| 0.25),
        off,
    };
    let events = [
        at(0, &cc(1, 0), None),
        at(10, &cc(1, 64), None),
        at(20, &cc(1, 127), None),
        at(30, &[0x4090_3C00, 0xC800_0000], Some(4)),
        at(150, &[0x4080_3C00, 0], None),
        at(200, &cc(1, 5), None),
        at(210, &cc(7, 100), None),
    ];
    let requests = Cell::default();
    with_events(&events, Some(0), &requests, |extensions, draw| {
        let ctx = context();
        let mut one = |events| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        let notes = one(vec![]);
        let shown = texts(&notes);
        assert_eq!(rows(&notes), 3, "{shown:?}");
        assert!(
            shown
                .iter()
                .any(|text| text == "Modulation ×3 (min:0, max:127)"),
            "{shown:?}"
        );
        assert!(
            shown.iter().any(|text| text == "Modulation, Volume ×2"),
            "{shown:?}"
        );
        requests.take();
        press(&mut one, egui::Key::D, Modifiers::NONE);
        use repl_extension_api::clips::{
            Change::{Remove, Set},
            Request,
        };
        let asked: Vec<_> = (requests.take().into_iter())
            .filter(|request| matches!(request, Request::Edit(_)))
            .collect();
        assert_eq!(
            asked,
            [Request::Edit(vec![Remove(0), Remove(1), Remove(2)])]
        );
        // A new position moves every CC folded into the row as far.
        press(&mut one, egui::Key::M, Modifiers::NONE);
        one(vec![super::Input::Text("1:1:100".into())]);
        press(&mut one, egui::Key::Enter, Modifiers::NONE);
        let moved: Vec<_> = (requests.take().into_iter())
            .filter_map(|request| match request {
                Request::Edit(changes) => Some(changes),
                _ => None,
            })
            .flatten()
            .map(|change| match change {
                Set { row, beat, words } => {
                    assert_eq!(words, events[row].words);
                    (row, (beat * 480.0).round() as i64)
                }
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(moved, [(0, 100), (1, 110), (2, 120)]);
        press(&mut one, egui::Key::V, Modifiers::NONE);
        assert_eq!(rows(&one(vec![])), 7);
    });
}

/// Rows: C4 on, CC1 twice, C4's note-off, CC1 twice. The hidden note-off does not split the
/// run of CCs; `d` on the row removes the CCs and leaves C4, and `m` leaves C4's note-off.
#[test]
fn a_hidden_note_off_does_not_split_a_fold() {
    let cc = |value: u32| [0x40B0_0100, value << 25];
    let at = |tick: u64, words: &[u32], off: Option<usize>| Event {
        beat: tick as f64 / 480.0,
        tick: Some(tick),
        words: words.to_vec(),
        length: off.map(|_| 0.5),
        off,
    };
    let events = [
        at(0, &[0x4090_3C00, 0xC800_0000], Some(3)),
        at(10, &cc(126), None),
        at(20, &cc(113), None),
        at(240, &[0x4080_3C00, 0], None),
        at(250, &cc(112), None),
        at(260, &cc(105), None),
    ];
    let requests = Cell::default();
    with_events(&events, Some(0), &requests, |extensions, draw| {
        let ctx = context();
        let mut one = |events| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        let notes = one(vec![]);
        let shown = texts(&notes);
        assert_eq!(rows(&notes), 2, "{shown:?}");
        assert!(
            shown
                .iter()
                .any(|text| text == "Modulation ×4 (min:105, max:126)"),
            "{shown:?}"
        );
        press(&mut one, egui::Key::J, Modifiers::NONE);
        requests.take();
        press(&mut one, egui::Key::D, Modifiers::NONE);
        use repl_extension_api::clips::{
            Change::{Remove, Set},
            Request,
        };
        let asked: Vec<_> = (requests.take().into_iter())
            .filter(|request| matches!(request, Request::Edit(_)))
            .collect();
        assert_eq!(
            asked,
            [Request::Edit(vec![
                Remove(1),
                Remove(2),
                Remove(4),
                Remove(5)
            ])]
        );
        press(&mut one, egui::Key::M, Modifiers::NONE);
        one(vec![super::Input::Text("1:1:100".into())]);
        press(&mut one, egui::Key::Enter, Modifiers::NONE);
        let moved: Vec<_> = (requests.take().into_iter())
            .filter_map(|request| match request {
                Request::Edit(changes) => Some(changes),
                _ => None,
            })
            .flatten()
            .map(|change| match change {
                Set { row, beat, .. } => (row, (beat * 480.0).round() as i64),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(moved, [(1, 100), (2, 110), (4, 340), (5, 350)]);
    });
}

/// The lines on top of rows, from the top: as cat-smf-editor draws them.
fn lines(shapes: &[Shape]) -> Vec<(f32, f32, Color32)> {
    let mut found: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::LineSegment { points, stroke } if points[0].y == points[1].y => {
                Some((points[0].y, stroke.width, stroke.color))
            }
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

/// Rows at beat 0 (twice), beat 7 (measure 3, after a 3/4 measure) and beat 8 (its beat 2),
/// with a row for each of beats 2 to 4 with no event and one for the empty measure 2: the
/// first row has a 1.5 line in beat 1's color, a measure a 1.5 line and a beat a 0.7 line,
/// dimmed in its beat's color; the second row of beat 0 has none.
#[test]
fn lines_mark_measures_and_beats() {
    let beat = |index: usize| BEAT_COLORS[index];
    with_pane(Some(0), &Cell::default(), |extensions, draw| {
        let ctx = context();
        let mut one = |events| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        one(vec![]);
        let shapes = one(vec![]);
        let found = lines(&shapes);
        let strokes: Vec<_> = found
            .iter()
            .map(|(_, width, color)| (*width, *color))
            .collect();
        let dim = |index: usize| beat(index).gamma_multiply(0.65);
        assert_eq!(
            strokes,
            [
                (1.5, beat(0)),
                (0.7, dim(1)),
                (0.7, dim(2)),
                (0.7, dim(3)),
                (1.5, dim(0)),
                (1.5, dim(0)),
                (0.7, dim(1)),
            ]
        );
        // MBT is drawn from the left of the row, under its header.
        let left = (shapes.iter())
            .find_map(|shape| match shape {
                Shape::Text(text) if text.galley.text() == "MBT" => Some(text.pos.x),
                _ => None,
            })
            .expect("MBT is drawn");
        let mut tops: Vec<(f32, String)> = (shapes.iter())
            .filter_map(|shape| match shape {
                Shape::Text(text) if text.pos.x == left && text.galley.text() != "MBT" => {
                    Some((text.pos.y, text.galley.text().to_owned()))
                }
                _ => None,
            })
            .collect();
        tops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let names: Vec<&str> = tops.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(
            names,
            ["1:1:0", "1:1:0", "1:2", "1:3", "1:4", "2", "3:1:0", "3:2:0"]
        );
        let marked: Vec<_> = tops
            .iter()
            .map(|(y, _)| {
                found
                    .iter()
                    .any(|(line, _, _)| (0.0..=4.0).contains(&(y - line)))
            })
            .collect();
        assert_eq!(
            marked,
            [true, false, true, true, true, true, true, true],
            "{tops:?} {found:?}"
        );
    });
}
