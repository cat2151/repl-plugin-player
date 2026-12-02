use eframe::egui::{self, emath::TSTransform, Ui};

pub(super) fn show(ui: &mut Ui, size: egui::Vec2, ja: bool) -> Option<TSTransform> {
    let id = ui.scope_id().with("viewport");
    let mut button_zoom = 1.0;
    let mut reset = false;
    ui.horizontal(|ui| {
        if ui.small_button("−").clicked() {
            button_zoom = 1.0 / 1.25;
        }
        if ui.small_button("+").clicked() {
            button_zoom = 1.25;
        }
        reset = ui.small_button(if ja { "全体" } else { "Fit" }).clicked();
    });

    let (allocated, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::drag());
    let area = ui.clip_rect().intersect(allocated);
    if !area.is_positive() {
        return None;
    }
    ui.set_clip_rect(area);
    let fit = (area.width() / size.x).min(area.height() / size.y).min(1.0);
    let manual: Option<(f32, egui::Vec2)> = if reset {
        ui.data_mut(|data| data.remove::<(f32, egui::Vec2)>(id));
        None
    } else {
        ui.data(|data| data.get_temp(id))
    };
    let fit_offset = (area.size() - size * fit) * 0.5;
    let (mut scale, mut offset) = manual.unwrap_or((fit, fit_offset));
    let mut anchor = area.center();
    let mut zoom = button_zoom;
    if response.contains_pointer() {
        let wheel = ui.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| {
                    let egui::Event::MouseWheel { unit, delta, .. } = event else {
                        return None;
                    };
                    Some(
                        delta.y
                            * match unit {
                                egui::MouseWheelUnit::Point => 1.0 / 40.0,
                                egui::MouseWheelUnit::Line => 1.0,
                                egui::MouseWheelUnit::Page => 4.0,
                            },
                    )
                })
                .sum::<f32>()
        });
        if let Some(pointer) = ui.ctx().pointer_hover_pos() {
            anchor = pointer;
            zoom *= 1.25_f32.powf(wheel);
        }
    }
    let next_scale = (scale * zoom).clamp(fit.min(0.1), 2.0);
    if next_scale != scale {
        // Keep the graph position under the anchor at the same screen position.
        let pivot = anchor - area.min;
        offset = pivot + (offset - pivot) * (next_scale / scale);
        scale = next_scale;
    }
    let can_pan = manual.is_some() || scale != fit;
    if can_pan && response.dragged_by(egui::PointerButton::Primary) {
        offset += if response.drag_started() {
            response.total_drag_delta().unwrap_or_default()
        } else {
            response.drag_delta()
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if manual.is_some() || scale != fit || offset != fit_offset {
        ui.data_mut(|data| data.insert_temp(id, (scale, offset)));
    }
    Some(TSTransform::new(area.min.to_vec2() + offset, scale))
}
