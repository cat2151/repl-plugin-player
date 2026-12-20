use super::*;
use serde_json::json;

fn window() -> Value {
    json!({"id":"main", "title":"User title", "widgets":[
        {"id":"a","type":"slider","label":"User label","binding":{"instanceId":7,"parameterId":3}}
    ]})
}

#[test]
fn callbacks_only_register_valid_definitions_and_same_id_updates() {
    enable(false);
    assert!(
        dispatch("ui.show", &json!({"definition":window()}))
            .unwrap_err()
            .contains("GUI")
    );
    enable(true);
    dispatch("ui.show", &json!({"definition":window()})).unwrap();
    let mut update = window();
    update["title"] = json!("Updated");
    dispatch("ui.show", &json!({"definition":update})).unwrap();
    assert_eq!(snapshot().len(), 1);
    assert_eq!(snapshot()[0].title, "Updated");
    dispatch("ui.close", &json!({"id":"main"})).unwrap();
    assert!(snapshot().is_empty());
    dispatch("ui.show", &json!({"definition":window()})).unwrap();
    assert_eq!(snapshot().len(), 1);
    for value in [
        json!(null),
        json!({"id":"bad"}),
        json!({"id":"x","title":"y","widgets":[{"id":"a","type":"slider","label":"z","binding":{"instanceId":-1,"parameterId":0}}]}),
    ] {
        assert!(dispatch("ui.show", &json!({"definition":value})).is_err());
    }
    assert_eq!(snapshot().len(), 1); // Atomic validation, no partial window.
    enable(false);
    assert!(snapshot().is_empty());
}

struct Fake {
    fingerprint: Value,
    value: f64,
    writes: Vec<(i32, i32, f64)>,
    missing: bool,
    readonly: bool,
}
impl Parameters for Fake {
    fn parameter(&mut self, _: &Binding) -> Result<Parameter, String> {
        if self.missing {
            return Err("disposed".into());
        }
        Ok(Parameter {
            fingerprint: self.fingerprint.clone(),
            min: 0.0,
            max: 1.0,
            readonly: self.readonly,
            discrete: false,
            value: self.value,
        })
    }
    fn set(&mut self, b: &Binding, value: f64) -> Result<(), String> {
        self.writes.push((b.instance, b.parameter, value));
        self.value = value;
        Ok(())
    }
}

#[test]
fn frames_preserve_windows_external_values_refresh_and_metadata_change_disables() {
    enable(true);
    dispatch("ui.show", &json!({"definition":window()})).unwrap();
    let ctx = eframe::egui::Context::default();
    let mut renderer = Renderer::default();
    let mut fake = Fake {
        fingerprint: json!("stable-parameter"),
        value: 0.2,
        writes: vec![],
        missing: false,
        readonly: false,
    };
    for _ in 0..3 {
        regression::frame(&ctx, &mut renderer, &mut fake, vec![]);
    }
    assert_eq!(snapshot().len(), 1);
    assert!(fake.writes.is_empty());
    fake.value = 0.7;
    let w = snapshot().remove(0);
    assert_eq!(
        renderer
            .test_read(&w, &w.widgets[0], &mut fake)
            .unwrap()
            .value,
        0.7
    );
    fake.fingerprint = json!("different-parameter-at-same-index");
    assert!(renderer.test_read(&w, &w.widgets[0], &mut fake).is_err());
    dispatch("ui.show", &json!({"definition":window()})).unwrap();
    let w = snapshot().remove(0);
    assert!(renderer.test_read(&w, &w.widgets[0], &mut fake).is_ok());
    fake.missing = true;
    assert!(renderer.test_read(&w, &w.widgets[0], &mut fake).is_err());
    enable(false);
}

#[test]
fn egui_input_writes_only_bound_parameter_and_readonly_never_writes() {
    use eframe::egui::{Event, Modifiers, PointerButton};
    enable(true);
    dispatch("ui.show", &json!({"definition":window()})).unwrap();
    let ctx = eframe::egui::Context::default();
    let mut renderer = Renderer::default();
    let mut fake = Fake {
        fingerprint: json!("stable"),
        value: 0.1,
        writes: vec![],
        missing: false,
        readonly: false,
    };
    let mut rect = None;
    for _ in 0..5 {
        rect = regression::frame(&ctx, &mut renderer, &mut fake, vec![]);
    }
    let rect = rect.unwrap();
    let position = eframe::egui::pos2(rect.left() + 65.0, rect.center().y);
    for pressed in [true, false] {
        regression::frame(
            &ctx,
            &mut renderer,
            &mut fake,
            vec![
                Event::PointerMoved(position),
                Event::PointerButton {
                    pos: position,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    assert!(!fake.writes.is_empty());
    assert!(
        fake.writes
            .iter()
            .all(|(instance, parameter, value)| *instance == 7
                && *parameter == 3
                && value.is_finite()
                && (0.0..=1.0).contains(value))
    );
    fake.readonly = true;
    let count = fake.writes.len();
    assert!(regression::frame(&ctx, &mut renderer, &mut fake, vec![]).is_none());
    assert_eq!(fake.writes.len(), count);
    fake.readonly = false;
    fake.fingerprint = json!("new-metadata-generation");
    assert!(regression::frame(&ctx, &mut renderer, &mut fake, vec![]).is_none());
    fake.missing = true;
    assert!(regression::frame(&ctx, &mut renderer, &mut fake, vec![]).is_none());
    assert_eq!(fake.writes.len(), count);
    enable(false);
}

#[test]
fn dialogs_wait_in_the_order_given_and_need_the_gui() {
    enable(false);
    assert!(dispatch("ui.dialog", &json!({"title":"t","text":"a"})).is_err());
    enable(true);
    dispatch("ui.dialog", &json!({"title":"t","text":"a"})).unwrap();
    dispatch("ui.dialog", &json!({"title":"t","text":"b"})).unwrap();
    assert!(dispatch("ui.dialog", &json!({"title":"t"})).is_err());
    assert_eq!(take_dialog().map(|d| d.text).as_deref(), Some("a"));
    assert_eq!(take_dialog().map(|d| d.text).as_deref(), Some("b"));
    assert_eq!(take_dialog(), None);
    enable(false);
}

fn choice_window() -> Value {
    json!({"id":"arp", "title":"Arp", "widgets":[
        {"id":"key","type":"choice","label":"Key","options":["C","D","E"],"value":1},
        {"id":"type","type":"choice","label":"Type","options":["up","down"],"value":0,"segmented":true},
        {"id":"note","type":"label","label":"text"}
    ]})
}

#[test]
fn choices_validate_and_poll_reports_the_picked_index_by_widget_id() {
    enable(true);
    assert_eq!(
        dispatch("ui.poll", &json!({"id":"arp"})).unwrap(),
        json!({"open":false, "values":{}})
    );
    for widget in [
        json!({"id":"k","type":"choice","label":"K","options":[],"value":0}),
        json!({"id":"k","type":"choice","label":"K","options":["C"],"value":1}),
        json!({"id":"k","type":"choice","label":"K","options":["C"]}),
        json!({"id":"k","type":"choice","label":"K","options":[""],"value":0}),
    ] {
        let definition = json!({"id":"bad","title":"t","widgets":[widget]});
        assert!(dispatch("ui.show", &json!({"definition":definition})).is_err());
    }
    dispatch("ui.show", &json!({"definition":choice_window()})).unwrap();
    let poll = || dispatch("ui.poll", &json!({"id":"arp"})).unwrap();
    assert_eq!(poll(), json!({"open":true, "values":{"key":1, "type":0}}));
    let window = snapshot().remove(0);
    choose(&window, "type", 1);
    choose(&window, "key", 3); // Out of range: ignored.
    assert_eq!(poll()["values"], json!({"key":1, "type":1}));
    // Shown again, the window starts from its definition; a stale pick is ignored.
    dispatch("ui.show", &json!({"definition":choice_window()})).unwrap();
    choose(&window, "key", 2);
    assert_eq!(poll()["values"], json!({"key":1, "type":0}));
    dispatch("ui.close", &json!({"id":"arp"})).unwrap();
    assert_eq!(poll()["open"], false);
    enable(false);
}

#[test]
fn clicking_a_segmented_option_and_a_dropdown_item_changes_the_polled_values() {
    use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, Shape};
    enable(true);
    dispatch("ui.show", &json!({"definition":choice_window()})).unwrap();
    let ctx = egui::Context::default();
    let mut renderer = Renderer::default();
    let mut fake = Fake {
        fingerprint: json!("unused"),
        value: 0.0,
        writes: vec![],
        missing: false,
        readonly: false,
    };
    let mut frame = |events: Vec<Event>| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            events,
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                for window in &snapshot() {
                    renderer.contents(ui, window, &mut fake, |_, _| {});
                }
            });
        });
        let texts: Vec<(String, Rect)> = (output.shapes.iter())
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    Rect::from_min_size(text.pos, text.galley.size()),
                )),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        texts
    };
    let click = |frame: &mut dyn FnMut(Vec<Event>) -> Vec<(String, Rect)>, text: &str| {
        let texts = frame(vec![]);
        let at = (texts.iter().find(|(t, _)| t == text))
            .unwrap_or_else(|| panic!("{text:?} is not drawn: {texts:?}"))
            .1
            .center();
        let press = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(at)]);
        frame(vec![press(true)]);
        frame(vec![press(false)]);
        frame(vec![]);
    };
    let poll = || dispatch("ui.poll", &json!({"id":"arp"})).unwrap()["values"].clone();
    click(&mut frame, "down");
    assert_eq!(poll(), json!({"key":1, "type":1}));
    click(&mut frame, "D");
    click(&mut frame, "E");
    assert_eq!(poll(), json!({"key":2, "type":1}));
    // The wheel over the closed dropdown steps its value, stopping at either end.
    let wheel = |y| Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, y),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    };
    let texts = frame(vec![]);
    let at = (texts.iter().find(|(t, _)| t == "E")).unwrap().1.center();
    frame(vec![Event::PointerMoved(at), wheel(1.0)]);
    assert_eq!(poll(), json!({"key":1, "type":1}));
    frame(vec![wheel(1.0), wheel(1.0)]);
    assert_eq!(poll(), json!({"key":0, "type":1}));
    frame(vec![wheel(-1.0)]);
    assert_eq!(poll(), json!({"key":1, "type":1}));
    frame(vec![Event::PointerMoved(Pos2::ZERO), wheel(-1.0)]);
    assert_eq!(poll(), json!({"key":1, "type":1}));
    assert!(fake.writes.is_empty());
    enable(false);
}

#[test]
fn the_wheel_over_a_closed_dropdown_does_not_scroll_the_pane_around_it() {
    use eframe::egui::{self, Event, Modifiers, Pos2, Rect, Shape};
    let mut widgets = vec![json!(
        {"id":"key","type":"choice","label":"Key","options":["C","D","E"],"value":1}
    )];
    widgets.extend(
        (0..40).map(|i| json!({"id":format!("l{i}"),"type":"label","label":format!("filler {i}")})),
    );
    enable(true);
    let definition = json!({"id":"tall", "title":"Tall", "widgets":widgets});
    dispatch("ui.show", &json!({"definition":definition})).unwrap();
    let ctx = egui::Context::default();
    let mut renderer = Renderer::default();
    let mut fake = Fake {
        fingerprint: json!("unused"),
        value: 0.0,
        writes: vec![],
        missing: false,
        readonly: false,
    };
    // Like the dock's script pane: the widgets in a vertical scroll area, here shorter
    // than they are.
    let mut frame = |events: Vec<Event>| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 150.0))),
            events,
            ..Default::default()
        };
        let mut offset = 0.0;
        let output = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let scroll = egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        for window in &snapshot() {
                            renderer.contents(ui, window, &mut fake, |_, _| {});
                        }
                    });
                offset = scroll.state.clamped_offset().y;
            });
        });
        let texts: Vec<(String, Pos2)> = (output.shapes.iter())
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    Rect::from_min_size(text.pos, text.galley.size()).center(),
                )),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        (texts, offset)
    };
    let find = |texts: &[(String, Pos2)], needle: &str| {
        (texts.iter().find(|(text, _)| text == needle))
            .unwrap_or_else(|| panic!("{needle:?} is not drawn"))
            .1
    };
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, -1.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    };
    // The wheel's scroll is smoothed over the following frames.
    let settled = |frame: &mut dyn FnMut(Vec<Event>) -> (Vec<(String, Pos2)>, f32)| {
        (0..30).map(|_| frame(vec![]).1).fold(0.0, f32::max)
    };
    let (texts, _) = frame(vec![]);
    let (dropdown, filler) = (find(&texts, "D"), find(&texts, "filler 0"));
    frame(vec![Event::PointerMoved(dropdown), wheel.clone()]);
    let poll = || dispatch("ui.poll", &json!({"id":"tall"})).unwrap()["values"].clone();
    assert_eq!(poll(), json!({"key":2}));
    assert_eq!(settled(&mut frame), 0.0);
    // Elsewhere in the pane the same wheel scrolls it.
    frame(vec![Event::PointerMoved(filler), wheel]);
    assert!(settled(&mut frame) > 0.0);
    assert_eq!(poll(), json!({"key":2}));
    enable(false);
}
