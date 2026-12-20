use super::super::{DISABLED_BRIGHTNESS, SURFACES, register, update};
use super::*;
use eframe::egui::{Pos2, RawInput, Shape, epaint::TextShape, vec2};
use serde_json::json;

const PAD: f32 = 110.0;

/// The label of a pad, drawn in a window `scale` times its size.
fn drawn(scale: f32, look: serde_json::Value, color: [u8; 3]) -> Vec<TextShape> {
    register(&json!({"id":"label", "width":PAD, "height":PAD, "regions":[
        {"rect":[0, 0, PAD, PAD], "color":color}
    ]}))
    .unwrap();
    update("label", &json!({"0":look})).unwrap();
    let ctx = egui::Context::default();
    crate::i18n::fonts(&ctx);
    let window = Rect::from_min_size(Pos2::ZERO, vec2(PAD, PAD) * scale);
    let input = || RawInput {
        screen_rect: Some(window),
        ..RawInput::default()
    };
    let draw = || {
        ctx.run_ui(input(), |ui| {
            let panel = egui::CentralPanel::default().frame(egui::Frame::NONE);
            panel.show(ui, |ui| {
                SURFACES.with_borrow_mut(|all| all.get_mut("label").unwrap().draw(ui, true));
            });
        })
    };
    draw().textures_delta.clear();
    let mut output = draw();
    output.textures_delta.clear();
    let texts = output.shapes.into_iter().filter_map(|s| match s.shape {
        Shape::Text(text) => Some(text),
        _ => None,
    });
    texts.collect()
}

fn luminance(color: Color32) -> f32 {
    let linear = Rgba::from(color);
    0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
}

#[test]
fn lines_stay_inside_the_region_and_keep_the_first_and_the_last() {
    let mut lines = vec!["A plugin whose name is wider than any pad of these tests".to_owned()];
    lines.extend((0..30).map(|i| format!("Folder {i} / フォルダの長い名前がここに入る")));
    lines.push("CR-909".into());
    let mut counts = Vec::new();
    for scale in [0.5, 1.0, 2.0] {
        let texts = drawn(scale, json!({"label":lines}), [218, 89, 103]);
        let region = Rect::from_min_size(Pos2::ZERO, vec2(PAD, PAD) * scale);
        let boxes: Vec<_> = texts
            .iter()
            .map(|text| text.galley.rect.translate(text.pos.to_vec2()))
            .collect();
        assert!(
            boxes.iter().all(|text| region.contains_rect(*text)),
            "{scale}: {boxes:?}"
        );
        for pair in boxes.windows(2) {
            assert!(pair[0].bottom() <= pair[1].top() + 0.5, "{scale}: {pair:?}");
        }
        let shown: Vec<_> = texts.iter().map(|text| text.galley.text()).collect();
        let tail = lines.len() + 1 - shown.len();
        assert!(shown.len() > 1 && shown[0] == lines[0], "{shown:?}");
        assert_eq!(shown[1..], lines[tail..]);
        assert!(texts[0].galley.elided);
        assert!(!texts.last().unwrap().galley.elided);
        counts.push(shown.len());
    }
    assert!(counts.is_sorted_by(|a, b| a < b), "{counts:?}");
    assert!(drawn(0.1, json!({"label":lines}), [0, 0, 0]).is_empty());
}

#[test]
fn text_is_readable_on_any_region_color() {
    let levels = [0, 40, 90, 130, 170, 215, 255];
    for r in levels {
        for g in levels {
            for (b, enabled) in [(60, true), (200, true), (200, false)] {
                let look = json!({"label":["Name"], "enabled":enabled});
                let text = drawn(1.0, look, [r, g, b]).remove(0).fallback_color;
                let mut background = Color32::from_rgb(r, g, b);
                if !enabled {
                    background = Color32::BLACK.lerp_to_gamma(background, DISABLED_BRIGHTNESS);
                }
                let (a, b) = (luminance(text) + 0.05, luminance(background) + 0.05);
                let contrast = a.max(b) / a.min(b);
                assert!(contrast >= 4.5, "{background:?}: {contrast}");
            }
        }
    }
}

#[test]
fn a_label_hides_the_user_directory_and_stays_until_replaced() {
    let profile = std::env::var("USERPROFILE").unwrap();
    let texts = drawn(
        2.0,
        json!({"label":[format!("{profile}\\a.sfz")]}),
        [0, 0, 0],
    );
    assert_eq!(texts[0].galley.text(), "~\\a.sfz");
    let shown = || {
        SURFACES.with_borrow(|all| {
            all.get("label").unwrap().definition.regions[0]
                .label
                .clone()
        })
    };
    update("label", &json!({"0":{"enabled":false}})).unwrap();
    assert_eq!(shown(), ["~\\a.sfz"]);
    update("label", &json!({"0":{"label":["b"]}})).unwrap();
    assert_eq!(shown(), ["b"]);
}
