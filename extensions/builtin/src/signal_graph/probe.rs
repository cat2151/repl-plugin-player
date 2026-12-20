//! Functions only the app's checks call, so the checks of this DLL live in the app.
use super::{layout::Lane, paint_node, Colors, NodeStyle};
use eframe::egui::{emath::TSTransform, Color32, Id, Rect, Ui};
use repl_extension_api::signal_graph::{Endpoint, Track};

/// Paints `track`'s node `node` at `rect` as a graph without activity does.
#[no_mangle]
pub fn repl_signal_graph_node_probe(ui: &mut Ui, track: &Track, node: &str, rect: Rect) {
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
