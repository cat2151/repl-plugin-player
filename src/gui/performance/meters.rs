use super::{DANGER, Load};
use eframe::egui::{self, Color32, Rect, Vec2};

pub(super) const WIDTH: f32 = 90.0;
const HEIGHT: f32 = 6.0;
/// A red part narrower than this cannot be noticed.
const MIN_RED: f32 = 2.0;
pub(super) const AVG: Color32 = Color32::from_rgb(90, 185, 135);
pub(super) const MAX: Color32 = Color32::from_rgb(225, 195, 80);
pub(super) const RED: Color32 = Color32::LIGHT_RED;

/// One bar as wide as the buffer length: the average, then up to the maximum.
pub(super) fn bar(ui: &mut egui::Ui, load: Option<&Load>) {
    let row_height = ui.text_style_height(&egui::TextStyle::Body);
    let (row, response) =
        ui.allocate_exact_size(Vec2::new(WIDTH, row_height), egui::Sense::hover());
    let rect = Rect::from_center_size(row.center(), Vec2::new(WIDTH, HEIGHT));
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);
    if let Some(load) = load {
        let width = |share: f64| WIDTH * share.clamp(0.0, 1.0) as f32;
        let (mut avg, mut max) = (width(load.avg()), width(load.max));
        let mut color = MAX;
        if load.is_dangerous() {
            color = RED;
            // A steady overload has its average at its maximum; red must still show.
            max = max.max(MIN_RED);
            avg = avg.min(max - width(1.0 - DANGER)).max(0.0);
        }
        let fill = |from: f32, to: f32, color| {
            if to > from {
                let part =
                    Rect::from_x_y_ranges(rect.left() + from..=rect.left() + to, rect.y_range());
                painter.rect_filled(part, 0.0, color);
            }
        };
        fill(0.0, avg, AVG);
        fill(avg, max, color);
    }
    response.on_hover_text(crate::i18n::t("performance_load_help"));
}
