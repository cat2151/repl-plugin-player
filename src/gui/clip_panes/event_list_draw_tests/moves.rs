//! What moving the cursor of `builtin/event-list` sounds, as in cat-smf-editor.
use super::{click_first, context, event, four_rows, frame, press, with_transport};
use eframe::egui::{self, Event as Input, Modifiers};
use repl_extension_api::clips::{Event, NoteOn, Request};
use std::cell::Cell;

/// Notes of group 0 and channel 0, as (key, velocity).
fn heard(notes: &[(u8, u8)], start: f64, length: f64) -> Request {
    let notes = notes.iter().map(|&(key, velocity)| (0, 0, key, velocity));
    heard_on(&notes.collect::<Vec<_>>(), start, length)
}

/// Notes as (group, channel, key, velocity).
fn heard_on(notes: &[(u8, u8, u8, u8)], start: f64, length: f64) -> Request {
    Request::Audition {
        notes: notes
            .iter()
            .map(|&(group, channel, key, velocity)| NoteOn {
                group,
                channel,
                key,
                velocity,
            })
            .collect(),
        start,
        length,
    }
}

fn silence() -> Request {
    heard(&[], 0.0, 0.0)
}

fn measure(beat: f64, end: f64) -> Request {
    Request::Play {
        beat,
        end: Some(end),
    }
}

/// Draws [`four_rows`] while the transport is `playing` and gives `asked(keys)`, the requests
/// of pressing `keys` after a click on the first row, whose own requests come first.
fn with_keys(
    playing: bool,
    check: impl FnOnce(Vec<Request>, &mut dyn FnMut(&[(egui::Key, Modifiers)]) -> Vec<Request>),
) {
    with_rows(&four_rows(), playing, check);
}

/// [`with_keys`] over `rows`.
fn with_rows(
    rows: &[Event],
    playing: bool,
    check: impl FnOnce(Vec<Request>, &mut dyn FnMut(&[(egui::Key, Modifiers)]) -> Vec<Request>),
) {
    let requests = Cell::default();
    with_transport(rows, Some(0), &requests, playing, |extensions, draw| {
        let ctx = context();
        let mut one = |events: Vec<Input>| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        let clicked = requests.take();
        let mut asked = |keys: &[(egui::Key, Modifiers)]| {
            for (key, modifiers) in keys {
                press(&mut one, *key, *modifiers);
            }
            requests.take()
        };
        check(clicked, &mut asked);
    });
}

/// A click hears every note-on at the row's tick; `j`/`k` hear only the landing note-on, for
/// its length, and a row with no note-on, or the row of a beat with no event, stops the
/// notes heard.
#[test]
fn j_hears_the_landing_note_and_a_click_the_chord() {
    with_keys(false, |clicked, asked| {
        let none = Modifiers::NONE;
        use egui::Key::{End, J, K};
        assert_eq!(clicked, [heard(&[(60, 100), (64, 100)], 0.0, 1.0)]);
        assert_eq!(asked(&[(J, none)]), [heard(&[(64, 100)], 0.0, 1.0)]);
        assert_eq!(asked(&[(J, none)]), [silence()]);
        // A MIDI 1.0 note-on with velocity 0 is no note-on.
        assert_eq!(asked(&[(End, none)]), [silence()]);
        assert_eq!(asked(&[(K, none)]), [heard(&[(67, 90)], 7.0, 1.0)]);
    });
}

/// `Shift+J`/`Shift+K` hear every note-on at the landing beat; between rows, nothing sounds.
#[test]
fn beat_moves_hear_the_chord() {
    with_keys(false, |_, asked| {
        use egui::Key::{Home, J, K};
        assert_eq!(asked(&[(J, Modifiers::SHIFT)]), [silence()]);
        assert_eq!(
            asked(&[(K, Modifiers::SHIFT)]),
            [heard(&[(60, 100), (64, 100)], 0.0, 1.0)]
        );
        assert_eq!(
            asked(&[(Home, Modifiers::NONE)]),
            [heard(&[(60, 100)], 0.0, 0.5)]
        );
    });
}

/// `l`/`h` play the landing measure from its start to the next measure's. Beat 4 starts a
/// 3/4 measure, so measure 2 is beats 4 to 7 and measure 3 beats 7 to 10.
#[test]
fn l_and_h_play_the_landing_measure() {
    with_keys(false, |_, asked| {
        let none = Modifiers::NONE;
        use egui::Key::{ArrowRight, H, L};
        assert_eq!(asked(&[(L, none)]), [measure(4.0, 7.0)]);
        assert_eq!(asked(&[(ArrowRight, none)]), [measure(7.0, 10.0)]);
        assert_eq!(asked(&[(H, none)]), [measure(4.0, 7.0)]);
    });
}

/// While playing, a click or a move stops playback before it sounds.
#[test]
fn moves_stop_playback_first() {
    with_keys(true, |clicked, asked| {
        let none = Modifiers::NONE;
        use egui::Key::{J, L};
        assert_eq!(
            clicked,
            [Request::Stop, heard(&[(60, 100), (64, 100)], 0.0, 1.0)]
        );
        assert_eq!(
            asked(&[(J, none)]),
            [Request::Stop, heard(&[(64, 100)], 0.0, 1.0)]
        );
        assert_eq!(asked(&[(L, none)]), [Request::Stop, measure(4.0, 7.0)]);
    });
}

/// Each note heard keeps its own velocity, channel and group: MIDI 2.0 C4 at velocity 30 and
/// E4 at 120 on group 1 channel 3 on beat 0, and a MIDI 1.0 G4 at 90 on channel 2 on beat 1.
#[test]
fn notes_sound_with_their_velocity_and_channel() {
    let rows = [
        event(0.0, 0, &[0x4090_3C00, 30 << 25], Some(0.5)),
        event(0.0, 0, &[0x4193_4000, 120 << 25], Some(0.5)),
        event(1.0, 480, &[0x2092_435A], Some(0.5)),
    ];
    with_rows(&rows, false, |clicked, asked| {
        use egui::Key::J;
        let c4 = (0, 0, 60, 30);
        let e4 = (1, 3, 64, 120);
        assert_eq!(clicked, [heard_on(&[c4, e4], 0.0, 0.5)]);
        assert_eq!(asked(&[(J, Modifiers::NONE)]), [heard_on(&[e4], 0.0, 0.5)]);
        let g4 = heard_on(&[(0, 2, 67, 90)], 1.0, 0.5);
        assert_eq!(asked(&[(J, Modifiers::NONE)]), [g4]);
    });
}
