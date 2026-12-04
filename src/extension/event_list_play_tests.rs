//! The transport and repeat keys of `builtin/event-list`.
use super::{click_first, context, four_rows, frame, press, unheard, with_pane, with_transport};
use eframe::egui::{self, Event as Input, Modifiers};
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
