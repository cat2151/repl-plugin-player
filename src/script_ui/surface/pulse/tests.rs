use super::super::{SURFACES, register, update};
use super::*;
use eframe::egui::{Pos2, RawInput, Shape, pos2, vec2};
use serde_json::json;

const REGIONS: [Rect; 2] = [
    Rect {
        min: pos2(0.0, 0.0),
        max: pos2(90.0, 100.0),
    },
    Rect {
        min: pos2(100.0, 0.0),
        max: pos2(190.0, 100.0),
    },
];

fn open() -> egui::Context {
    let regions = REGIONS.map(|r| {
        let (min, size) = (r.min, r.size());
        json!({"rect":[min.x, min.y, size.x, size.y], "color":[88, 120, 216]})
    });
    register(&json!({"id":"pulse", "width":200, "height":100, "regions":regions})).unwrap();
    update("pulse", &json!({"0":{"label":["A"]}, "1":{"label":["B"]}})).unwrap();
    let ctx = egui::Context::default();
    // egui itself asks for more frames after the first one.
    for _ in 0..5 {
        render(&ctx);
    }
    ctx
}

/// What is drawn, and whether another frame was asked for.
fn render(ctx: &egui::Context) -> (Vec<Shape>, bool) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0))),
        ..RawInput::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let panel = egui::CentralPanel::default().frame(egui::Frame::NONE);
        panel.show(ui, |ui| {
            SURFACES.with_borrow_mut(|all| all.get_mut("pulse").unwrap().draw(ui, true));
        });
    });
    output.textures_delta.clear();
    let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    let shapes = output.shapes.into_iter().map(|shape| shape.shape);
    (shapes.collect(), delay < Duration::from_secs(1))
}

/// The alpha of the light over each region.
fn lights(shapes: &[Shape]) -> [Option<u8>; 2] {
    REGIONS.map(|region| {
        shapes.iter().find_map(|shape| match shape {
            Shape::Rect(rect) if rect.rect == region && !rect.fill.is_opaque() => {
                Some(rect.fill.a())
            }
            _ => None,
        })
    })
}

fn age(by: Duration) {
    SURFACES.with_borrow_mut(|all| {
        let region = &mut all.get_mut("pulse").unwrap().definition.regions[1];
        region.pulsed = Instant::now().checked_sub(by);
        assert!(region.pulsed.is_some());
    });
}

#[test]
fn a_pulse_lights_its_region_fades_and_stops_asking_for_frames() {
    let ctx = open();
    let (unlit, repaints) = render(&ctx);
    assert_eq!(lights(&unlit), [None, None]);
    assert!(!repaints);

    update("pulse", &json!({"1":{"pulse":true}})).unwrap();
    let (shapes, repaints) = render(&ctx);
    let [None, Some(first)] = lights(&shapes) else {
        panic!("{shapes:?}");
    };
    assert!(first > 64 && repaints, "{first}");

    age(FADE / 2);
    let (shapes, repaints) = render(&ctx);
    let later = lights(&shapes)[1].unwrap();
    assert!(
        later > 0 && later < first / 2 && repaints,
        "{first} {later}"
    );

    age(FADE);
    render(&ctx);
    let (after, repaints) = render(&ctx);
    assert_eq!(after, unlit);
    assert!(!repaints);

    update("pulse", &json!({"1":{"pulse":true}})).unwrap();
    assert!(lights(&render(&ctx).0)[1].is_some());
}

#[test]
fn the_label_keeps_its_color_and_is_outlined_over_the_light() {
    let ctx = open();
    let texts = || {
        let colors = render(&ctx).0.into_iter().filter_map(|shape| match shape {
            Shape::Text(text) if text.galley.text() == "B" => {
                Some(text.override_text_color.unwrap_or(text.fallback_color))
            }
            _ => None,
        });
        colors.collect::<Vec<_>>()
    };
    let unlit = texts();
    let &[color] = unlit.as_slice() else {
        panic!("{unlit:?}");
    };
    update("pulse", &json!({"1":{"pulse":true}})).unwrap();
    let lit = texts();
    assert_eq!((lit.len(), lit.last()), (5, Some(&color)));
    assert!(lit[..4].iter().all(|outline| *outline != color));
}
