use super::{backgrounds, controls, layout, tooltip, Colors, NodeStyle};
use eframe::egui::{self, vec2, Rect, Stroke, Ui};
use egui::emath::TSTransform;
use repl_extension_api::signal_graph::Clip;

const PULSE_INTENSITY: f32 = 0.1;

pub(super) fn paint_node(
    ui: &Ui,
    node: &layout::Node,
    transform: TSTransform,
    colors: Colors,
    clips: Option<&[Clip]>,
    ja: bool,
    NodeStyle {
        track_control,
        border_color,
        pulse,
        buttons,
        portrait,
    }: NodeStyle<'_>,
) -> Option<egui::Response> {
    let rect = transform * node.rect;
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let scale = transform.scaling;
    let pulse = pulse * PULSE_INTENSITY;
    let painter = ui.painter();
    let visuals = &ui.visuals().widgets.inactive;
    let background = if node.bypassed {
        ui.visuals().faint_bg_color
    } else {
        visuals.bg_fill
    };
    painter.rect_filled(
        rect,
        4.0 * scale,
        background.lerp_to_gamma(colors.pulse, 0.35 * pulse),
    );
    let bounds = rect.shrink(4.0 * scale);
    let image = if let Some(portrait) = portrait {
        portrait.paint_crop(ui, bounds);
        true
    } else {
        backgrounds::paint(ui, node, bounds)
    };
    let border = border_color.map_or(visuals.bg_stroke, |color| {
        Stroke::new((2.0 * scale).max(1.0), color)
    });
    painter.rect_stroke(rect, 4.0 * scale, border, egui::StrokeKind::Inside);
    if pulse > 0.0 {
        painter.rect_stroke(
            rect,
            4.0 * scale,
            Stroke::new((2.5 * scale).max(1.3), colors.pulse.gamma_multiply(pulse)),
            egui::StrokeKind::Outside,
        );
    }
    let text_color = visuals.text_color();
    let font = egui::FontId::proportional(13.0 * scale);
    let mut label_rect = rect;
    if buttons.iter().any(Option::is_some) {
        label_rect.min.x += controls::LABEL_INSET * scale;
    }
    if node.plugin_instance.is_some() {
        label_rect.max.x -= controls::LABEL_INSET * scale;
    }
    let galley = painter.layout(
        node.label.clone(),
        font,
        text_color,
        label_rect.width() - 18.0 * scale,
    );
    let text_painter = painter.with_clip_rect(label_rect.shrink(5.0 * scale));
    let text_rect = Rect::from_center_size(label_rect.center(), galley.size());
    if image {
        text_painter.rect_filled(
            text_rect.expand(2.0 * scale),
            2.0 * scale,
            background.gamma_multiply(0.92),
        );
    }
    text_painter.galley(text_rect.min, galley, text_color);
    let mut port_hovered = false;
    for &(output, midi, bus) in &node.pins {
        let Some(position) = node.pin(output, midi, bus) else {
            continue;
        };
        let position = transform * position;
        painter.circle_filled(
            position,
            (3.2 * scale).max(1.0),
            if midi { colors.event } else { colors.audio },
        );
        let pin = Rect::from_center_size(position, vec2(10.0, 10.0) * scale);
        if !port_hovered && ui.rect_contains_pointer(pin) {
            port_hovered = true;
            ui.interact(pin, node.id.with((output, midi, bus)), egui::Sense::hover())
                .on_hover_ui(|ui| tooltip::node_details(ui, node, clips, Some((midi, bus)), ja));
        }
    }
    let clickable = track_control || node.plugin_instance.is_some();
    let sense = if clickable {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let mut response = ui.interact(rect, node.id, sense);
    let mut button_hovered = false;
    for button in buttons.iter().flatten() {
        button_hovered |= button.show(ui, node, transform);
    }
    if !port_hovered && !button_hovered {
        response = response.on_hover_ui(|ui| tooltip::node_details(ui, node, clips, None, ja));
    }
    if clickable {
        response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    clickable.then_some(response)
}
