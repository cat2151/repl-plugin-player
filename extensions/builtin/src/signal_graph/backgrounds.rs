//! The image of a plugin behind its node.
use super::layout::Node;
use eframe::egui::{self, Color32, Pos2, Rect, Ui};

pub(super) fn paint(ui: &Ui, node: &Node, bounds: Rect) -> bool {
    let (Some(format), Some(id)) = (&node.plugin_format, &node.plugin_id) else {
        return false;
    };
    let Some(texture) = plugin_images::texture(ui.ctx(), format, id) else {
        return false;
    };
    let size = texture.resolution_vec2();
    let size = size * (bounds.width() / size.x).min(bounds.height() / size.y);
    let center = egui::pos2(bounds.right() - size.x * 0.5, bounds.center().y);
    ui.painter().image(
        texture.id(),
        Rect::from_center_size(center, size),
        Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
        Color32::WHITE.gamma_multiply(if node.bypassed { 0.32 } else { 0.75 }),
    );
    true
}
