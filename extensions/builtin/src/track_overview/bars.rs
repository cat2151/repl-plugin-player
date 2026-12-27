//! The zoom bars along the pane's top (time) and left (tracks) edges, as cat-smf-editor's
//! timelines draw and use them: a click zooms in around the clicked place and brings it to
//! the middle, a right click zooms out, the wheel zooms around the pointer, and a drag makes
//! the dragged span fill the view.
use super::view::{self, View};
use eframe::egui::{self, Color32, Rect};

pub const BAR: f32 = 24.0;
/// The bar's color while hovered, and its drag span's.
const ACTIVE: Color32 = Color32::from_rgb(0xe6, 0xdb, 0x74);
const IDLE: Color32 = Color32::from_gray(75);
/// A drag this short is no span.
const SHORTEST: f32 = 2.0;

/// The top bar, the left bar below it, and the rest of `area`.
pub fn zones(area: Rect) -> ([Rect; 2], Rect) {
    let top = area.top() + BAR.min(area.height());
    let left = area.left() + BAR.min(area.width());
    let inner = Rect::from_min_max(egui::pos2(left, top), area.max);
    let bars = [
        Rect::from_min_max(area.min, egui::pos2(area.right(), top)),
        Rect::from_min_max(
            egui::pos2(area.left(), top),
            egui::pos2(left, area.bottom()),
        ),
    ];
    (bars, inner)
}

/// Draws both bars and zooms `view` by what was done on them. `viewport` is where the
/// scrolled content shows; `least` is the zoom that shows all of it.
pub fn show(ui: &egui::Ui, zones: [Rect; 2], viewport: Rect, view: &mut View, least: egui::Vec2) {
    for (axis, zone) in zones.into_iter().enumerate() {
        let id = ui.scope_id().with(("track-overview-zoom", axis));
        let response = ui.interact(zone, id, egui::Sense::click_and_drag());
        let hovered = response.hovered();
        let (fill, text) = match hovered {
            true => (ACTIVE, Color32::BLACK),
            false => (IDLE, Color32::from_gray(220)),
        };
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(zone));
        painter.rect_filled(zone.shrink(2.0), 2.0, fill);
        let size = if axis == 0 { 11.0 } else { 9.0 };
        let font = egui::FontId::monospace(size);
        painter.text(
            zone.center(),
            egui::Align2::CENTER_CENTER,
            "zoom",
            font,
            text,
        );
        let length = viewport.size()[axis].max(0.0);
        let local = |p: egui::Pos2| (p[axis] - viewport.min[axis]).clamp(0.0, length);
        if response.drag_started_by(egui::PointerButton::Primary) {
            let origin = ui.input(|input| input.pointer.press_origin());
            view.bar_drag = origin.map(|p| (axis, local(p)));
        }
        let mut gesture = None;
        let dragging = view.bar_drag.filter(|(a, _)| *a == axis);
        if let Some(((_, start), at)) = dragging.zip(response.interact_pointer_pos()) {
            let end = local(at);
            let mut span = zone;
            span.min[axis] = viewport.min[axis] + start.min(end);
            span.max[axis] = viewport.min[axis] + start.max(end);
            painter.rect_filled(span, 0.0, ACTIVE.gamma_multiply(0.5));
            if response.drag_stopped() && (start - end).abs() > SHORTEST {
                let factor = length * view::FIT / (start - end).abs();
                gesture = Some((factor, ((start + end) / 2.0, length / 2.0)));
            }
        }
        if response.drag_stopped() {
            view.bar_drag = None;
        }
        if let Some(at) = response.interact_pointer_pos().map(local) {
            if response.clicked() {
                gesture = Some((view::CLICK, (at, length / 2.0)));
            } else if response.secondary_clicked() {
                gesture = Some((1.0 / view::CLICK, (at, length / 2.0)));
            }
        }
        if hovered && view.bar_drag.is_none() {
            let delta = ui.input_mut(|input| {
                let delta = std::mem::take(&mut input.smooth_scroll_delta);
                if delta.y != 0.0 {
                    delta.y
                } else {
                    delta.x
                }
            });
            if let Some(at) = response.hover_pos().filter(|_| delta != 0.0) {
                gesture = Some((view::wheel(delta), (local(at), local(at))));
            }
        }
        if let Some((factor, anchor)) = gesture {
            view.zoom(axis, factor, anchor, least[axis]);
        }
    }
}
