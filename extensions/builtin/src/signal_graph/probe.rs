//! Functions only the app's checks call, so the checks of this DLL live in the app.
//! `pngs` stand for cat-plugin-player's `plugin-icons` and `entries` for its
//! `plugin-list-cache.json`.
use super::backgrounds::{cache_id, legacy_identity, Cache, Entry, Images};
use super::{layout::Lane, paint_node, Colors, NodeStyle};
use eframe::egui::{emath::TSTransform, Color32, ColorImage, Id, Rect, Ui};
use repl_extension_api::signal_graph::{Endpoint, Track};

fn images(pngs: &[(String, ColorImage)], entries: &str) -> Images {
    let mut images = Images::default();
    images.pngs = pngs.iter().cloned().collect();
    images.index(serde_json::from_str::<Vec<Entry>>(entries).unwrap());
    images
}

/// The name of the image a plugin is drawn with.
#[no_mangle]
pub fn repl_signal_graph_thumbnail(
    pngs: &[(String, ColorImage)],
    entries: &str,
    format: &str,
    id: &str,
) -> Option<String> {
    let images = images(pngs, entries);
    images.find(format, id).map(|(name, _)| name.to_owned())
}

/// The name cat-plugin-player gave an image before it shared one by name and vendor.
#[no_mangle]
pub fn repl_signal_graph_legacy_thumbnail(format: &str, id: &str) -> String {
    legacy_identity(format, id)
}

/// Paints `track`'s node `node` at `rect` as a graph without activity does.
#[no_mangle]
pub fn repl_signal_graph_node_probe(
    ui: &mut Ui,
    pngs: &[(String, ColorImage)],
    entries: &str,
    track: &Track,
    node: &str,
    rect: Rect,
) {
    let cache = Cache::default();
    let _ = cache.set(images(pngs, entries));
    ui.data_mut(|data| data.insert_temp(cache_id(), cache));
    let mut lane = Lane::new(track, "Track".into(), Id::unique("track"), false);
    let node = lane
        .nodes
        .get_mut(&Endpoint::Node { id: node.into() })
        .unwrap();
    node.rect = rect;
    let colors = Colors {
        audio: Color32::BLUE,
        event: Color32::RED,
        pulse: Color32::WHITE,
    };
    paint_node(
        ui,
        node,
        TSTransform::IDENTITY,
        colors,
        None,
        false,
        NodeStyle::plain(0.0),
    );
}
