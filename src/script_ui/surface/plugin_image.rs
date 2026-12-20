//! A plugin's image, pale over the color of a region.
use eframe::egui::{self, Color32, Rect, pos2};
use serde::Deserialize;

const OPACITY: f32 = 0.35;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct PluginImage {
    format: String,
    plugin_id: String,
}

/// Covers `rect`, cutting off what sticks out. Returns whether there is an image.
pub(super) fn draw(ui: &egui::Ui, rect: Rect, image: &PluginImage) -> bool {
    let Some(texture) = plugin_images::texture(ui.ctx(), &image.format, &image.plugin_id) else {
        return false;
    };
    let size = texture.resolution_vec2();
    let shown = rect.size() / (rect.width() / size.x).max(rect.height() / size.y);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), shown / size);
    let tint = Color32::WHITE.gamma_multiply(OPACITY);
    ui.painter().image(texture.id(), rect, uv, tint);
    true
}

#[cfg(test)]
mod tests;
