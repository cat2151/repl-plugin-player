//! Values typed into a cell of `builtin/event-list`, `.`, `Ctrl+Z` and the rows `Ctrl+D` and
//! `Shift+O` insert.
use super::{
    click_first, context, frame, press, unheard, with_events, Event, Input, Modifiers, Shape,
};
use eframe::egui::{self, Color32};
use repl_extension_api::clips::{
    Change::{Insert, Set},
    Request,
};
use std::cell::Cell;

/// The frame of a field whose text reads as no value (`event_list/field.rs`).
const INVALID: Color32 = Color32::from_rgb(0xe0, 0x30, 0x30);

fn invalid(shapes: &[Shape]) -> bool {
    shapes.iter().any(|shape| match shape {
        Shape::Rect(rect) => rect.stroke.color == INVALID,
        Shape::Vec(shapes) => invalid(shapes),
        _ => false,
    })
}

/// Rows: CC7, C4 on, C4 off (tick 240), D4 on (tick 480), D4 off (tick 720); velocity 100.
/// In Raw mode, `Shift+V`, `p`, `g` and `m` type into the cursor's row and `Enter` asks for the change; `.`
/// makes the last value again on another row; `Ctrl+Z` asks to undo. A text that reads as
/// nothing has a red frame and `Enter` keeps it; `Escape` drops it.
#[test]
fn typed_cells_ask_to_set_rows() {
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
    ];
    let requests = Cell::default();
    with_events(&events, Some(0), &requests, |extensions, draw| {
        let ctx = context();
        let mut one = |events: Vec<Input>| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        // The note-offs are rows in Raw mode.
        press(&mut one, egui::Key::V, Modifiers::NONE);
        let (none, shift) = (Modifiers::NONE, Modifiers::SHIFT);
        use egui::Key::{Enter, Escape, Home, Period, G, J, M, P, V, Z};
        let typed = |one: &mut dyn FnMut(Vec<Input>) -> Vec<Shape>,
                     keys: &[(egui::Key, Modifiers)],
                     text: &str| {
            type_into(one, keys, text);
            unheard(&requests)
        };
        let set = |row: usize, tick: u64, words: [u32; 2]| Set {
            row,
            beat: tick as f64 / 480.0,
            words: words.to_vec(),
        };
        let edit = |changes| vec![Request::Edit(changes)];

        assert!(
            typed(&mut one, &[(V, shift)], "64").is_empty(),
            "the CC has no velocity"
        );
        assert_eq!(
            typed(&mut one, &[(J, none), (V, shift)], "64"),
            edit(vec![set(1, 0, [0x4090_3C00, 0x8000_0000])])
        );
        press(&mut one, J, none);
        press(&mut one, J, none);
        press(&mut one, Period, none);
        assert_eq!(
            unheard(&requests),
            edit(vec![set(3, 480, [0x4090_3E00, 0x8000_0000])])
        );
        press(&mut one, Z, Modifiers::CTRL);
        assert_eq!(unheard(&requests), [Request::Undo]);

        assert_eq!(
            typed(&mut one, &[(P, none)], "E5"),
            edit(vec![set(3, 480, on(76)), set(4, 720, off(76))])
        );
        assert_eq!(
            typed(&mut one, &[(G, none)], "480"),
            edit(vec![set(4, 960, off(62))])
        );
        assert_eq!(
            typed(&mut one, &[(M, none)], "1:3:000"),
            edit(vec![set(3, 960, on(62)), set(4, 1200, off(62))])
        );
        // Beat 5 of a 4/4 measure is no position.
        assert!(typed(&mut one, &[(M, none)], "1:5:000").is_empty());
        press(&mut one, Escape, none);
        assert!(unheard(&requests).is_empty());

        press(&mut one, Home, none);
        press(&mut one, J, none);
        press(&mut one, V, shift);
        let shapes = one(vec![Input::Text("abc".into())]);
        assert!(invalid(&shapes), "abc has no red frame");
        press(&mut one, Enter, none);
        let shapes = one(vec![]);
        assert!(invalid(&shapes), "Enter dropped the field of abc");
        assert!(unheard(&requests).is_empty());
        press(&mut one, Escape, none);
        let shapes = one(vec![]);
        assert!(!invalid(&shapes), "Escape kept the field");
        assert!(
            typed(&mut one, &[(J, none), (V, shift)], "64").is_empty(),
            "a note-off has no velocity"
        );
    });
}

/// Presses `keys`, types `text` and presses `Enter`.
fn type_into(
    one: &mut dyn FnMut(Vec<Input>) -> Vec<Shape>,
    keys: &[(egui::Key, Modifiers)],
    text: &str,
) {
    let mut one = |events| one(events);
    for (key, modifiers) in keys {
        press(&mut one, *key, *modifiers);
    }
    one(vec![Input::Text(text.into())]);
    press(&mut one, egui::Key::Enter, Modifiers::NONE);
}

/// In Raw mode, rows: CC7, C4 (0 to 240), D4 (480 to 720), and E4 from tick 1440 in the 4/4 measure 1 to
/// 2160 in the 3/4 measure 2. `Ctrl+D` copies measure 1 to measure 2's start with E4's
/// note-off, and copies nothing of measure 2, whose only row is that note-off; `Shift+O`
/// adds a copy of the row; `r` sets its words, as words or bytes apart, when they are one
/// whole message; `t` moves the row alone to the previous row's tick plus the delta.
#[test]
fn rows_are_inserted_and_raw_and_delta_typed() {
    let on = |key: u32| [0x4090_0000 | key << 8, 0xC800_0000];
    let off = |key: u32| [0x4080_0000 | key << 8, 0];
    let at = |tick: u64, words: &[u32], off: Option<usize>| Event {
        beat: tick as f64 / 480.0,
        tick: Some(tick),
        words: words.to_vec(),
        length: off.map(|_| 0.5),
        off,
    };
    let cc = [0x40B0_0700, 0xC800_0000];
    let events = [
        at(0, &cc, None),
        at(0, &on(60), Some(2)),
        at(240, &off(60), None),
        at(480, &on(62), Some(4)),
        at(720, &off(62), None),
        at(1440, &on(64), Some(6)),
        at(2160, &off(64), None),
    ];
    let requests = Cell::default();
    with_events(&events, Some(0), &requests, |extensions, draw| {
        let ctx = context();
        let mut one = |events: Vec<Input>| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        // The note-offs are rows in Raw mode.
        press(&mut one, egui::Key::V, Modifiers::NONE);
        let none = Modifiers::NONE;
        use egui::Key::{End, Enter, Escape, Home, Period, D, J, O, R, T};
        let insert = |row: usize, tick: u64, words: &[u32]| Insert {
            row,
            beat: tick as f64 / 480.0,
            words: words.to_vec(),
        };
        let set = |row: usize, tick: u64, words: &[u32]| Set {
            row,
            beat: tick as f64 / 480.0,
            words: words.to_vec(),
        };
        let edit = |changes| vec![Request::Edit(changes)];

        press(&mut one, D, Modifiers::CTRL);
        assert_eq!(
            unheard(&requests),
            edit(vec![
                insert(0, 1920, &cc),
                insert(1, 1920, &on(60)),
                insert(2, 2160, &off(60)),
                insert(3, 2400, &on(62)),
                insert(4, 2640, &off(62)),
                insert(5, 3360, &on(64)),
                insert(6, 4080, &off(64)),
            ])
        );
        press(&mut one, End, none);
        press(&mut one, D, Modifiers::CTRL);
        assert!(
            unheard(&requests).is_empty(),
            "measure 2 has only a note-off"
        );

        press(&mut one, Home, none);
        press(&mut one, J, none);
        press(&mut one, O, Modifiers::SHIFT);
        assert_eq!(unheard(&requests), edit(vec![insert(1, 0, &on(60))]));

        let d4 = [0x4090_3E00, 0xC800_0000];
        let typed = |one: &mut dyn FnMut(Vec<Input>) -> Vec<Shape>, key, text: &str| {
            type_into(one, &[(key, Modifiers::NONE)], text);
            unheard(&requests)
        };
        assert_eq!(
            typed(&mut one, R, "40903e00 c8000000"),
            edit(vec![set(1, 0, &d4)])
        );
        assert_eq!(
            typed(&mut one, R, "40 90 3E 00 C8 00 00 00"),
            edit(vec![set(1, 0, &d4)])
        );
        // A MIDI 2.0 message is two words.
        press(&mut one, R, none);
        let shapes = one(vec![Input::Text("40903e00".into())]);
        assert!(invalid(&shapes), "one word of two has no red frame");
        press(&mut one, Enter, none);
        assert!(unheard(&requests).is_empty());
        press(&mut one, Escape, none);

        press(&mut one, J, none);
        assert_eq!(typed(&mut one, T, "120"), edit(vec![set(2, 120, &off(60))]));
        press(&mut one, J, none);
        press(&mut one, Period, none);
        assert_eq!(unheard(&requests), edit(vec![set(3, 360, &on(62))]));
        assert!(
            typed(&mut one, T, "-5").is_empty(),
            "a delta is never negative"
        );
        press(&mut one, Escape, none);
        assert!(unheard(&requests).is_empty());
    });
}
