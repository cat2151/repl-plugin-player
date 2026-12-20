use super::super::{SURFACES, close, finish_frame, poll, register};
use super::*;
use eframe::egui::{Modifiers, PointerButton, Pos2, RawInput, Rect, TextEdit, pos2, vec2};
use serde_json::{Value, json};

const ID: &str = "keys";

struct Window {
    ctx: egui::Context,
    text: String,
    shows_surface: bool,
}

impl Window {
    /// The surface below a text field.
    fn new() -> Self {
        register(&json!({"id":ID, "width":200, "height":100, "regions":[
            {"rect":[0, 0, 200, 100], "color":[40, 50, 60]}
        ]}))
        .unwrap();
        let mut window = Self {
            ctx: egui::Context::default(),
            text: String::new(),
            shows_surface: true,
        };
        window.frame(true, vec![]);
        window
    }

    /// The key events of one frame, as `["down A", "up A"]`.
    fn frame(&mut self, focused: bool, events: Vec<Event>) -> Vec<String> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 140.0))),
            events,
            focused,
            ..RawInput::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            let panel = egui::CentralPanel::default().frame(egui::Frame::NONE);
            panel.show(ui, |ui| {
                ui.add(TextEdit::singleline(&mut self.text));
                if self.shows_surface {
                    SURFACES.with_borrow_mut(|all| all.get_mut(ID).unwrap().draw(ui, true));
                }
            });
        });
        output.textures_delta.clear();
        finish_frame();
        let polled = poll(ID);
        let name = |event: &Value| {
            let kind = event["kind"].as_str()?.strip_prefix("key")?;
            Some(format!("{kind} {}", event["key"].as_str()?))
        };
        let events = polled["events"].as_array().unwrap();
        events.iter().filter_map(name).collect()
    }

    fn click(&mut self, pos: Pos2) -> Vec<String> {
        let mut keys = vec![];
        for pressed in [true, false] {
            let button = Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            keys.extend(self.frame(true, vec![Event::PointerMoved(pos), button]));
        }
        keys.extend(self.frame(true, vec![]));
        keys
    }
}

const SURFACE: Pos2 = pos2(100.0, 90.0);
const FIELD: Pos2 = pos2(60.0, 8.0);

fn key(key: Key, pressed: bool) -> Event {
    named(key, key, pressed, Modifiers::NONE)
}

fn named(key: Key, place: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: Some(place),
        pressed,
        repeat: false,
        modifiers,
    }
}

#[test]
fn held_keys_come_once_each_and_chords_with_modifiers_do_not() {
    let mut window = Window::new();
    let nothing = window.frame(true, vec![key(Key::A, true), key(Key::A, false)]);
    assert!(nothing.is_empty(), "before the pane had the focus");
    assert!(window.click(SURFACE).is_empty());
    let chord = vec![key(Key::A, true), key(Key::Num1, true)];
    assert_eq!(window.frame(true, chord), ["down A", "down 1"]);
    // The repeats of a held key, and a click, change nothing.
    assert!(window.frame(true, vec![key(Key::A, true)]).is_empty());
    assert!(window.click(SURFACE).is_empty());
    assert_eq!(window.frame(true, vec![key(Key::A, false)]), ["up A"]);
    for modifiers in [
        Modifiers::CTRL,
        Modifiers::SHIFT,
        Modifiers::ALT,
        Modifiers::COMMAND,
    ] {
        let stroke = [true, false].map(|down| named(Key::S, Key::S, down, modifiers));
        assert!(window.frame(true, stroke.into()).is_empty());
    }
    // With Shift, the key "1" is released as "!".
    let shifted = named(Key::Exclamationmark, Key::Num1, false, Modifiers::SHIFT);
    assert_eq!(window.frame(true, vec![shifted]), ["up 1"]);
    close(ID);
}

#[test]
fn arrows_and_tab_leave_the_focus_on_the_pane() {
    let mut window = Window::new();
    window.click(SURFACE);
    for walk in [Key::ArrowUp, Key::ArrowLeft, Key::Tab] {
        window.frame(true, vec![key(walk, true)]);
        window.frame(true, vec![key(walk, false)]);
    }
    assert_eq!(window.frame(true, vec![key(Key::Z, true)]), ["down Z"]);
    close(ID);
}

#[test]
fn losing_the_focus_lets_the_held_keys_go_once() {
    let mut window = Window::new();
    let hold = |window: &mut Window| {
        window.click(SURFACE);
        let held = window.frame(true, vec![key(Key::Q, true)]);
        assert_eq!(held, ["down Q"]);
    };
    // To the text field, which then takes the text.
    hold(&mut window);
    assert_eq!(window.click(FIELD), ["up Q"]);
    let typed = vec![key(Key::W, true), Event::Text("w".into())];
    assert!(window.frame(true, typed).is_empty());
    assert_eq!(window.text, "w");
    window.frame(true, vec![key(Key::W, false), key(Key::Q, false)]);
    // To another OS window.
    hold(&mut window);
    let left = window.frame(false, vec![Event::WindowFocused(false)]);
    assert_eq!(left, ["up Q"]);
    assert!(
        window
            .frame(true, vec![Event::WindowFocused(true)])
            .is_empty()
    );
    // Behind another tab.
    hold(&mut window);
    window.shows_surface = false;
    assert_eq!(window.frame(true, vec![]), ["up Q"]);
    assert!(window.frame(true, vec![key(Key::Q, false)]).is_empty());
    close(ID);
}
