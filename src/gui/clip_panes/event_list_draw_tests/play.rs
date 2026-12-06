//! The transport and repeat keys of `builtin/event-list`.
use super::{
    click_first, context, four_rows, frame, is_mbt, outlined, press, unheard, with_clips,
    with_pane, with_transport, Transport,
};
use eframe::egui::{self, epaint::Shape, Event as Input, Modifiers};
use repl_extension_api::clips::Request;
use std::cell::Cell;

/// While stopped, `Space` plays from the cursor, `Shift+Space` stops and drops the repeat and
/// `Ctrl+Space` asks for nothing; `a` repeats the measures of the selection or of the cursor,
/// and `Shift+A` clears the repeat. Beat 4 starts a 3/4 measure, so measure 3 is beats 7 to 10.
#[test]
fn space_plays_and_a_repeats_measures() {
    let requests = Cell::default();
    with_pane(Some(0), &requests, |extensions, draw| {
        let ctx = context();
        let mut one = |events: Vec<Input>| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
        click_first(&mut one);
        let mut asked = |keys: &[(egui::Key, Modifiers)]| {
            for (key, modifiers) in keys {
                press(&mut one, *key, *modifiers);
            }
            unheard(&requests)
        };
        let (none, shift, ctrl) = (Modifiers::NONE, Modifiers::SHIFT, Modifiers::CTRL);
        use egui::Key::{End, Escape, Space, A, J, S};
        assert_eq!(
            asked(&[(Space, none)]),
            [Request::Play {
                beat: 0.0,
                end: None
            }]
        );
        // The last row is at beat 8, in measure 3.
        assert_eq!(
            asked(&[(End, none), (Space, none)]),
            [Request::Play {
                beat: 8.0,
                end: None
            }]
        );
        let stop = [Request::Stop, Request::ClearRepeat];
        assert_eq!(asked(&[(Space, shift)]), stop);
        assert!(asked(&[(Space, ctrl)]).is_empty());
        let measure_3 = Request::Repeat {
            start: 7.0,
            end: 10.0,
        };
        assert_eq!(asked(&[(A, none)]), [measure_3]);
        assert_eq!(asked(&[(A, shift)]), [Request::ClearRepeat]);
        let selected = asked(&[(egui::Key::Home, none), (S, none), (J, none), (A, none)]);
        assert_eq!(
            selected,
            [Request::Repeat {
                start: 0.0,
                end: 4.0
            }]
        );
        let measures = asked(&[(End, none), (A, none)]);
        assert_eq!(
            measures,
            [Request::Repeat {
                start: 0.0,
                end: 10.0
            }]
        );
        let cleared = asked(&[(Escape, none), (A, none)]);
        let measure_3 = Request::Repeat {
            start: 7.0,
            end: 10.0,
        };
        assert_eq!(cleared, [measure_3]);
    });
}

/// While playing, `Space` plays from the cursor again instead of stopping, `Shift+Space` stops
/// and drops the repeat and `Ctrl+Space` asks for nothing.
#[test]
fn space_plays_again_while_playing() {
    let requests = Cell::default();
    with_transport(
        &four_rows(),
        Some(0),
        &requests,
        true,
        |extensions, draw| {
            let ctx = context();
            let mut one = |events: Vec<Input>| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
            click_first(&mut one);
            requests.take();
            let mut asked = |modifiers| {
                press(&mut one, egui::Key::Space, modifiers);
                requests.take()
            };
            assert_eq!(
                asked(Modifiers::NONE),
                [Request::Play {
                    beat: 0.0,
                    end: None
                }]
            );
            assert_eq!(
                asked(Modifiers::SHIFT),
                [Request::Stop, Request::ClearRepeat]
            );
            assert!(asked(Modifiers::CTRL).is_empty());
        },
    );
}

/// While playing, the app's beat puts the cursor on the first row there, beat 7's G4 at
/// `3:1:0`, without asking to stop.
#[test]
fn the_apps_beat_puts_the_cursor_there_while_playing() {
    let requests = Cell::default();
    let transport = Transport {
        playing: true,
        reveal: Some(7.0),
        ..Transport::default()
    };
    with_clips(
        &four_rows(),
        Some(0),
        &requests,
        &transport,
        |extensions, draw| {
            let ctx = context();
            let mut one = |events: Vec<Input>| frame(&ctx, 0.0, events, |ui| draw(ui, extensions));
            // The first frame lays out no rows yet.
            one(vec![]);
            let shapes = one(vec![]);
            let [cursor] = outlined(&shapes)[..] else {
                panic!("not one cursor row: {:?}", outlined(&shapes));
            };
            let in_cursor = |text: &str| {
                shapes.iter().any(|shape| match shape {
                    Shape::Text(t) => {
                        let at = egui::Rect::from_min_size(t.pos, t.galley.size()).center();
                        cursor.contains(at)
                            && (t.galley.text() == text || is_mbt(t.galley.text(), text))
                    }
                    _ => false,
                })
            };
            assert!(in_cursor("3:1:0") && in_cursor("G4"));
            assert!(requests.take().is_empty());
        },
    );
}
