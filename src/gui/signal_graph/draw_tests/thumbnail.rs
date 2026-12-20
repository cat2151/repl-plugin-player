//! The plugin image the builtin DLL paints behind a node's label.
use eframe::egui::{self, Color32, ColorImage, Rect, Shape};
use plugin_images::{Images, legacy_identity, provide};
use repl_extension_api::signal_graph::Track;
use serde_json::{Value, json};

fn images<const N: usize>(pngs: [(&str, ColorImage); N], entries: &Value) -> Images {
    let pngs = pngs.map(|(name, image)| (name.to_owned(), image));
    Images::new(pngs.into(), entries.to_string().as_bytes())
}

fn find<'a>(images: &'a Images, format: &str, id: &str) -> Option<&'a str> {
    images.find(format, id).map(|(name, _)| name)
}

#[test]
fn signal_graph_paints_a_shared_thumbnail_behind_the_plugin_label() {
    // cat-plugin-player's shared filename for "Synth" by "Vendor".
    let name = "shared-221fc7c5aca0443d6f3bacc06a181570a83b7bae8b4661d72fc67016cee66f6b";
    let image = ColorImage::filled([30, 20], Color32::BLUE);
    let legacy = legacy_identity("VST3", "vst-id");
    let entries = json!([
        {"plugin": {"format":"CLAP","id":"clap-id","name":" Synth ","vendor":"Vendor"}},
        {"plugin": {"format":"VST3","id":"vst-id","name":"synth","vendor":"vendor"}}
    ]);
    let shared = images([(name, image.clone()), (&legacy, image)], &entries);
    assert_eq!(find(&shared, "CLAP", "clap-id"), Some(name));
    assert_eq!(find(&shared, "VST3", "vst-id"), Some(name));
    assert_eq!(find(&shared, "CLAP", "unknown"), None);

    let track: Track = serde_json::from_value(json!({
        "nodes": [{"id":"instrument","name":"Synth","plugin_format":"CLAP",
                   "plugin_id":"clap-id","bypassed":false}],
        "inputs":0,"outputs":0,"muted":false,"solo":false
    }))
    .unwrap();
    let rect = Rect::from_min_size(egui::pos2(12.0, 12.0), egui::vec2(124.0, 42.0));
    // SAFETY: The signature of the DLL's export.
    let paint = unsafe {
        crate::extension::probe::<fn(&mut egui::Ui, &Track, &str, Rect)>(
            "builtin",
            b"repl_signal_graph_node_probe",
        )
    }
    .unwrap();
    let ctx = egui::Context::default();
    // The DLL draws what the app keeps in the context: both read the images only once.
    provide(&ctx, shared);
    let output = ctx.run_ui(egui::RawInput::default(), |ui| {
        paint(ui, &track, "instrument", rect);
    });
    let (image_index, image_bounds) = output
        .shapes
        .iter()
        .enumerate()
        .find_map(|(i, shape)| match &shape.shape {
            Shape::Mesh(mesh) => Some((i, mesh.calc_bounds())),
            _ => None,
        })
        .unwrap();
    let label_index = output
        .shapes
        .iter()
        .position(
            |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == "Synth"),
        )
        .unwrap();
    assert!(image_index < label_index);
    assert!(rect.contains_rect(image_bounds));
    assert_eq!(image_bounds.width() / image_bounds.height(), 1.5);
    output.drop_without_applying_deltas();

    let old = [(legacy.as_str(), ColorImage::filled([2, 2], Color32::BLUE))];
    assert_eq!(
        find(&images(old, &entries), "CLAP", "clap-id"),
        Some(legacy.as_str())
    );
}
