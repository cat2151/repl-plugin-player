//! `builtin/event-list` drawn headless through the app's loader.
use super::{context, frame};
use crate::extension::Extensions;
use eframe::egui::{self, epaint::Shape, Color32, Event as Input, Modifiers, PointerButton};
use repl_extension_api::{
    clips::{ClipPane, Event, Request, Signature, Track},
    Frame,
};
use std::cell::Cell;

#[path = "event_list_cell_tests.rs"]
mod cell;
#[path = "event_list_look_tests.rs"]
mod look;
#[path = "event_list_mode_tests.rs"]
mod mode;
#[path = "event_list_move_tests.rs"]
mod moves;
#[path = "event_list_play_tests.rs"]
mod play;

fn texts(shapes: &[Shape]) -> Vec<String> {
    let text = |shape: &Shape| match shape {
        Shape::Text(text) => Some(text.galley.text().to_owned()),
        _ => None,
    };
    shapes.iter().filter_map(text).collect()
}

fn event(beat: f64, tick: u64, words: &[u32], length: Option<f64>) -> Event {
    Event {
        beat,
        tick: Some(tick),
        words: words.to_vec(),
        length,
        off: None,
    }
}

/// Draws `builtin/event-list` with four rows through `show(extensions, ui, frame)`.
fn with_pane<R>(
    selected: Option<usize>,
    requests: &Cell<Vec<Request>>,
    show: impl FnOnce(&mut Extensions, &dyn Fn(&mut egui::Ui, &mut Extensions)) -> R,
) -> R {
    with_transport(&four_rows(), selected, requests, false, show)
}

fn four_rows() -> [Event; 4] {
    // MIDI 2.0 C4 and E4 at velocity 100 on beat 0; a MIDI 1.0 G4 at velocity 90 on beat 7.
    [
        event(0.0, 0, &[0x4090_3C00, 0xC800_0000], Some(0.5)),
        event(0.0, 0, &[0x4090_4000, 0xC800_0000], Some(1.0)),
        event(7.0, 3360, &[0x2090_435A], Some(1.0)),
        event(8.0, 3840, &[0x2090_4300], None),
    ]
}

/// Draws `builtin/event-list` with `events` through `show(extensions, ui, frame)`.
fn with_events<R>(
    events: &[Event],
    selected: Option<usize>,
    requests: &Cell<Vec<Request>>,
    show: impl FnOnce(&mut Extensions, &dyn Fn(&mut egui::Ui, &mut Extensions)) -> R,
) -> R {
    with_transport(events, selected, requests, false, show)
}

/// Draws `builtin/event-list` with `events` while the transport is `playing`.
fn with_transport<R>(
    events: &[Event],
    selected: Option<usize>,
    requests: &Cell<Vec<Request>>,
    playing: bool,
    show: impl FnOnce(&mut Extensions, &dyn Fn(&mut egui::Ui, &mut Extensions)) -> R,
) -> R {
    let transport = Transport {
        playing,
        ..Transport::default()
    };
    with_clips(events, selected, requests, &transport, show)
}

/// The transport the pane is drawn with: the playhead and the repeat in beats, and the beat
/// the app has the cursor put on in every frame.
#[derive(Default)]
struct Transport {
    playing: bool,
    playhead: f64,
    repeat: Option<(f64, f64)>,
    reveal: Option<f64>,
}

/// Draws `builtin/event-list` with `events` and `transport`.
fn with_clips<R>(
    events: &[Event],
    selected: Option<usize>,
    requests: &Cell<Vec<Request>>,
    transport: &Transport,
    show: impl FnOnce(&mut Extensions, &dyn Fn(&mut egui::Ui, &mut Extensions)) -> R,
) -> R {
    let tracks = [Track {
        track_id: "t".into(),
        label: "Track 0".into(),
    }];
    let signatures = [
        Signature {
            start: 0.0,
            numerator: 4,
            denominator: 4,
        },
        Signature {
            start: 4.0,
            numerator: 3,
            denominator: 4,
        },
    ];
    let selected = Cell::new(selected);
    let mut extensions = Extensions::default();
    let draw = |ui: &mut egui::Ui, extensions: &mut Extensions| {
        // Each instance's own focus, as the app gives each pane; the keys go through the
        // app's `keybinds.toml`.
        let focus = ui.scope_id().with("event-list-focus");
        let keys = crate::gui::event_list_keys::take(ui, focus);
        let data = Frame {
            step_sequencer: None,
            pattern_song: None,
            active_notes: &[],
            range: None,
            language: "en",
            audio: None,
            track_pitches: &[],
            signal_graph: None,
            voicevox: None,
            audio_comparison: None,
            clips: Some(ClipPane {
                tracks: &tracks,
                selected: &selected,
                notes: &[],
                events,
                signatures: &signatures,
                playhead: transport.playhead,
                playing: transport.playing,
                repeat: transport.repeat,
                requests,
                focus,
                keys: &keys,
                reveal: transport.reveal,
            }),
        };
        extensions.show("builtin/event-list", ui, &data);
    };
    show(&mut extensions, &draw)
}

fn draw(selected: Option<usize>) -> Vec<String> {
    with_pane(selected, &Cell::default(), |extensions, draw| {
        let shapes = frame(&context(), 0.0, vec![], |ui| draw(ui, extensions));
        texts(&shapes)
    })
}

/// Whether `text` is the MBT `mbt` with its parts right-aligned, as `1:1:  0` is `1:1:0`.
fn is_mbt(text: &str, mbt: &str) -> bool {
    let parts: Vec<&str> = text.split(':').map(str::trim).collect();
    parts.join(":") == mbt && parts.iter().all(|part| !part.is_empty())
}

/// Clicks the first row at `1:1:0` in frames drawn by `one`, which gives the pane focus.
fn click_first(one: &mut impl FnMut(Vec<Input>) -> Vec<Shape>) {
    // The first frame lays out no rows yet.
    one(vec![]);
    let shapes = one(vec![]);
    let first = shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Text(text) if is_mbt(text.galley.text(), "1:1:0") => Some(text.pos),
            _ => None,
        })
        .expect("1:1:0 is drawn")
        + egui::vec2(2.0, 2.0);
    let click = |pressed| Input::PointerButton {
        pos: first,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    one(vec![Input::PointerMoved(first)]);
    one(vec![click(true)]);
    one(vec![click(false)]);
}

/// In Raw mode (`v`): the measure after a 4/4 one is 3/4, so beat 7 starts measure 3; a
/// MIDI 1.0 note-on with velocity 0 is no note-on.
#[test]
fn rows_show_position_note_and_velocity() {
    let texts = with_pane(Some(0), &Cell::default(), |extensions, draw| {
        let ctx = context();
        let mut one = |events: Vec<Input>| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        press(&mut one, egui::Key::V, Modifiers::NONE);
        texts(&one(vec![]))
    });
    for cell in [
        "1:1:0",
        "3:1:0",
        "3:2:0",
        "C4",
        "G4",
        "100",
        "90",
        "240",
        "480",
        "3360",
        "40 90 3C 00 C8 00 00 00",
        "20 90 43 00",
    ] {
        assert!(texts.iter().any(|text| text == cell), "{cell} in {texts:?}");
    }
    assert_eq!(texts.iter().filter(|text| *text == "G4").count(), 1);
}

#[test]
fn no_rows_without_a_track() {
    let texts = draw(None);
    assert!(!texts.iter().any(|text| text == "C4"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "MBT"));
}

/// The color of the cursor's outline and text, as cat-smf-editor's.
const CURSOR: Color32 = Color32::LIGHT_BLUE;

/// The rows outlined as the cursor's, left to right.
fn outlined(shapes: &[Shape]) -> Vec<egui::Rect> {
    let mut found: Vec<_> = (shapes.iter())
        .filter_map(|shape| match shape {
            Shape::Rect(rect)
                if rect.stroke.color == CURSOR
                    && rect.stroke.width == 1.0
                    && rect.fill == Color32::TRANSPARENT =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.left().total_cmp(&b.left()));
    found
}

/// Two instances side by side, as the app draws each under its own id: a click and `j` in
/// the left one move only its cursor.
#[test]
fn each_instance_has_its_own_cursor() {
    with_pane(Some(0), &Cell::default(), |extensions, draw| {
        let ctx = context();
        let mut two = |events: Vec<Input>| {
            frame(&ctx, 0.0, events, |ui| {
                ui.columns(2, |columns| {
                    for (index, column) in columns.iter_mut().enumerate() {
                        column.push_id(("builtin/event-list", index), |ui| draw(ui, extensions));
                    }
                });
            })
        };
        // The first frame lays out no rows yet.
        two(vec![]);
        let shapes = two(vec![]);
        // The first row's position in the left instance.
        let first = shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text(text) if is_mbt(text.galley.text(), "1:1:0") => Some(text.pos),
                _ => None,
            })
            .min_by(|a, b| a.x.total_cmp(&b.x))
            .expect("1:1:0 is drawn");
        let at = first + egui::vec2(2.0, 2.0);
        let press = |pressed| Input::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        two(vec![Input::PointerMoved(at)]);
        two(vec![press(true)]);
        two(vec![press(false)]);
        let clicked = outlined(&two(vec![]));
        let key = |pressed| Input::Key {
            key: egui::Key::J,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        two(vec![key(true)]);
        two(vec![key(false)]);
        let moved = outlined(&two(vec![]));
        let middle = 200.0;
        assert_eq!(clicked.len(), 1, "{clicked:?}");
        assert!(clicked[0].right() <= middle && clicked[0].contains(first + egui::vec2(2.0, 2.0)));
        assert_eq!(moved.len(), 1, "{moved:?}");
        assert!(moved[0].right() <= middle && moved[0].top() > clicked[0].top());
    });
}

/// `Enter` and `Shift+Enter` ask for nothing, as in cat-smf-editor: a move already hears the
/// row it lands on.
#[test]
fn enter_asks_for_nothing() {
    let requests = Cell::default();
    with_pane(Some(0), &requests, |extensions, draw| {
        let ctx = context();
        let mut one = |events: Vec<Input>| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        requests.take();
        for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
            press(&mut one, egui::Key::Enter, modifiers);
            assert_eq!(requests.take(), [], "{modifiers:?}");
        }
    });
}

/// The requests asked for, without what the cursor's moves hear (`event_list_move_tests.rs`).
fn unheard(requests: &Cell<Vec<Request>>) -> Vec<Request> {
    let heard = |request: &Request| matches!(request, Request::Audition { .. });
    let taken = requests.take().into_iter();
    taken.filter(|request| !heard(request)).collect()
}

/// Presses and releases `key` in frames drawn by `one`.
fn press(one: &mut impl FnMut(Vec<Input>) -> Vec<Shape>, key: egui::Key, modifiers: Modifiers) {
    let event = |pressed| Input::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    one(vec![event(true)]);
    one(vec![event(false)]);
}

/// In Raw mode, `d` removes the cursor's row with its partner note-on or note-off, `c` every row outside
/// the selection and `q` moves the cursor's note-on to the nearest sixteenth with its
/// note-off. Rows: CC7, C4 on, D4 on (tick 130), C4 off, D4 off (tick 370), E4 on and off.
#[test]
fn d_c_and_q_ask_to_edit_rows() {
    let on = |key: u32| [0x4090_0000 | key << 8, 0xC800_0000];
    let off = |key: u32| [0x4080_0000 | key << 8, 0];
    let at = |tick: u64, words: &[u32], off: Option<usize>| Event {
        off,
        ..event(tick as f64 / 480.0, tick, words, off.map(|_| 0.5))
    };
    let events = [
        at(0, &[0x40B0_0700, 0xC800_0000], None),
        at(0, &on(60), Some(3)),
        at(130, &on(62), Some(4)),
        at(240, &off(60), None),
        at(370, &off(62), None),
        at(480, &on(64), Some(6)),
        at(720, &off(64), None),
    ];
    let requests = Cell::default();
    with_events(&events, Some(0), &requests, |extensions, draw| {
        let ctx = context();
        let mut one = |events: Vec<Input>| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        // The note-offs are rows in Raw mode.
        press(&mut one, egui::Key::V, Modifiers::NONE);
        let mut asked = |keys: &[egui::Key]| {
            for key in keys {
                press(&mut one, *key, Modifiers::NONE);
            }
            unheard(&requests)
        };
        use egui::Key::{Home, C, D, J, Q, S};
        use repl_extension_api::clips::Change::{Remove, Set};
        assert_eq!(
            asked(&[J, J, D]),
            [Request::Edit(vec![Remove(2), Remove(4)])]
        );
        // A note-off takes its note-on along.
        assert_eq!(
            asked(&[J, J, D]),
            [Request::Edit(vec![Remove(2), Remove(4)])]
        );
        assert_eq!(asked(&[Home, D]), [Request::Edit(vec![Remove(0)])]);
        assert!(asked(&[C]).is_empty(), "c needs a selection");
        assert_eq!(
            asked(&[Home, S, J, J, J, J, C]),
            [Request::Edit(vec![Remove(5), Remove(6)])]
        );
        let quantized = asked(&[Home, J, J, Q]);
        let [Request::Edit(changes)] = &quantized[..] else {
            panic!("{quantized:?} is no edit");
        };
        let moved: Vec<_> = changes
            .iter()
            .map(|change| match change {
                Set { row, beat, words } => (*row, (beat * 480.0).round(), words.clone()),
                other => panic!("{other:?} sets no row"),
            })
            .collect();
        assert_eq!(
            moved,
            [(2, 120.0, on(62).to_vec()), (4, 360.0, off(62).to_vec())]
        );
        assert!(asked(&[Home, Q]).is_empty(), "a CC is not quantized");
        assert!(asked(&[J, Q]).is_empty(), "C4 is on the grid");
    });
}
