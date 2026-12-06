//! The plugin thumbnail the builtin DLL reads from cat-plugin-player's cache and paints
//! behind a node's label.
use eframe::egui::{self, Color32, ColorImage, Rect, Shape};
use repl_extension_api::signal_graph::Track;
use serde_json::json;

type Pngs = [(String, ColorImage)];

/// The builtin DLL's `symbol`.
///
/// # Safety
/// `T` must be the signature the DLL exports `symbol` with.
unsafe fn builtin<T: Copy>(symbol: &[u8]) -> T {
    crate::extension::probe("builtin", symbol).unwrap()
}

fn find(pngs: &Pngs, entries: &str, format: &str, id: &str) -> Option<String> {
    // SAFETY: The signature of the DLL's export.
    let find = unsafe {
        builtin::<fn(&Pngs, &str, &str, &str) -> Option<String>>(b"repl_signal_graph_thumbnail")
    };
    find(pngs, entries, format, id)
}

fn legacy(format: &str, id: &str) -> String {
    // SAFETY: The signature of the DLL's export.
    unsafe {
        builtin::<fn(&str, &str) -> String>(b"repl_signal_graph_legacy_thumbnail")(format, id)
    }
}

#[test]
fn signal_graph_paints_a_shared_thumbnail_behind_the_plugin_label() {
    // cat-plugin-player's shared filename for "Synth" by "Vendor".
    let name = "shared-221fc7c5aca0443d6f3bacc06a181570a83b7bae8b4661d72fc67016cee66f6b";
    let image = ColorImage::filled([30, 20], Color32::BLUE);
    let pngs = [
        (name.to_owned(), image.clone()),
        (legacy("VST3", "vst-id"), image),
    ];
    let entries = json!([
        {"plugin": {"format":"CLAP","id":"clap-id","name":" Synth ","vendor":"Vendor"}},
        {"plugin": {"format":"VST3","id":"vst-id","name":"synth","vendor":"vendor"}}
    ])
    .to_string();
    assert_eq!(find(&pngs, &entries, "CLAP", "clap-id").unwrap(), name);
    assert_eq!(find(&pngs, &entries, "VST3", "vst-id").unwrap(), name);
    assert!(find(&pngs, &entries, "CLAP", "unknown").is_none());

    let track: Track = serde_json::from_value(json!({
        "nodes": [{"id":"instrument","name":"Synth","plugin_format":"CLAP",
                   "plugin_id":"clap-id","bypassed":false}],
        "inputs":0,"outputs":0,"muted":false,"solo":false
    }))
    .unwrap();
    let rect = Rect::from_min_size(egui::pos2(12.0, 12.0), egui::vec2(124.0, 42.0));
    // SAFETY: The signature of the DLL's export.
    let paint = unsafe {
        builtin::<fn(&mut egui::Ui, &Pngs, &str, &Track, &str, Rect)>(
            b"repl_signal_graph_node_probe",
        )
    };
    let ctx = egui::Context::default();
    let output = ctx.run_ui(egui::RawInput::default(), |ui| {
        paint(ui, &pngs, &entries, &track, "instrument", rect);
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

    let legacy = legacy("VST3", "vst-id");
    let pngs = [(legacy.clone(), ColorImage::filled([2, 2], Color32::BLUE))];
    assert_eq!(find(&pngs, &entries, "CLAP", "clap-id").unwrap(), legacy);
}
