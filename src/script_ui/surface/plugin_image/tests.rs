use super::super::{SURFACES, register, update};
use super::*;
use eframe::egui::{ColorImage, Pos2, RawInput, Shape, vec2};
use plugin_images::{Images, legacy_identity, provide};
use serde_json::{Value, json};

const REGION: Rect = Rect {
    min: pos2(10.0, 20.0),
    max: pos2(110.0, 100.0),
};
const COLOR: [u8; 3] = [218, 89, 103];
/// A blue PNG, 3 by 2 pixels.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0, 2, 8, 2, 0,
    0, 0, 18, 22, 241, 77, 0, 0, 0, 20, 73, 68, 65, 84, 120, 156, 99, 100, 96, 248, 207, 0, 6, 76,
    16, 138, 129, 129, 1, 0, 17, 43, 1, 3, 126, 238, 122, 238, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66,
    96, 130,
];

fn context(size: [usize; 2]) -> egui::Context {
    let image = ColorImage::filled(size, Color32::BLUE);
    let ctx = egui::Context::default();
    let name = legacy_identity("CLAP", "synth");
    provide(&ctx, Images::new([(name, image)].into(), &[]));
    ctx
}

/// What is drawn in and over a region that got `look`, from the region's color on.
fn drawn(ctx: &egui::Context, look: Value) -> Vec<Shape> {
    let (min, size) = (REGION.min, REGION.size());
    register(&json!({"id":"image", "width":200, "height":120, "regions":[
        {"rect":[min.x, min.y, size.x, size.y], "color":COLOR}
    ]}))
    .unwrap();
    update("image", &json!({"0":look})).unwrap();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 120.0))),
        ..RawInput::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let panel = egui::CentralPanel::default().frame(egui::Frame::NONE);
        panel.show(ui, |ui| {
            SURFACES.with_borrow_mut(|all| all.get_mut("image").unwrap().draw(ui, true));
        });
    });
    output.textures_delta.clear();
    let shapes = output.shapes.into_iter().map(|shape| shape.shape);
    shapes
        .skip_while(|shape| !matches!(shape, Shape::Rect(rect) if rect.rect == REGION))
        .collect()
}

fn look(id: &str) -> Value {
    json!({"label":["Synth", "Patch"], "image":{"format":"CLAP", "pluginId":id}})
}

#[test]
fn an_image_covers_the_region_unstretched_below_the_outlined_label() {
    for size in [[30, 20], [20, 30], [27, 10]] {
        let shapes = drawn(&context(size), look("synth"));
        let [Shape::Rect(_), Shape::Mesh(mesh), texts @ ..] = shapes.as_slice() else {
            panic!("{shapes:?}");
        };
        assert_eq!(mesh.calc_bounds(), REGION);
        let shown = Rect::from_points(&mesh.vertices.iter().map(|v| v.uv).collect::<Vec<_>>());
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        assert!(whole.expand(1e-5).contains_rect(shown), "{size:?}: {shown}");
        let pixels = shown.size() * vec2(size[0] as f32, size[1] as f32);
        assert!((pixels.x / pixels.y - REGION.aspect_ratio()).abs() < 1e-4);
        assert!((shown.width().max(shown.height()) - 1.0).abs() < 1e-5);
        assert_eq!(
            mesh.vertices[0].color,
            Color32::WHITE.gamma_multiply(OPACITY)
        );

        let colors: Vec<_> = texts
            .iter()
            .map(|shape| match shape {
                Shape::Text(text) => (
                    text.galley.text(),
                    text.override_text_color.unwrap_or(text.fallback_color),
                ),
                _ => panic!("{shape:?}"),
            })
            .collect();
        let line = |text| {
            [
                [(text, Color32::WHITE); 4].as_slice(),
                &[(text, Color32::BLACK)],
            ]
            .concat()
        };
        assert_eq!(colors, [line("Synth"), line("Patch")].concat());
    }
}

#[test]
fn a_region_without_an_image_has_its_color_and_a_plain_label() {
    let ctx = context([30, 20]);
    let mut disabled = look("synth");
    disabled["enabled"] = json!(false);
    for look in [
        look("unknown"),
        disabled,
        json!({"label":["Synth", "Patch"]}),
    ] {
        let shapes = drawn(&ctx, look);
        assert!(
            matches!(
                shapes.as_slice(),
                [Shape::Rect(_), Shape::Text(_), Shape::Text(_)]
            ),
            "{shapes:?}"
        );
    }
    assert!(update("image", &json!({"0":{"image":{"format":"CLAP"}}})).is_err());
}

#[test]
fn files_that_cannot_be_read_have_no_image() {
    let root = std::env::temp_dir().join(format!("repl-plugin-images-{}", std::process::id()));
    assert!(Images::load(&root).find("CLAP", "synth").is_none());
    let icons = root.join("plugin-icons");
    std::fs::create_dir_all(&icons).unwrap();
    let file = |id| icons.join(legacy_identity("CLAP", id) + ".png");
    std::fs::write(file("synth"), PNG).unwrap();
    std::fs::write(file("broken"), &PNG[..40]).unwrap();
    let images = Images::load(&root);
    std::fs::remove_dir_all(&root).unwrap();
    let (_, image) = images.find("CLAP", "synth").unwrap();
    assert_eq!(
        (image.resolution(), image.pixels()[0]),
        ([3, 2], Color32::BLUE)
    );
    assert!(images.find("CLAP", "broken").is_none());
}
