//! The vertical zoom bar left of the grid, drawn and stepped like cat-smf-editor's timeline
//! zoom bars. A click zooms in and a right click out around the clicked height, the wheel
//! around the pointer, and a drag makes the dragged span fill the view. The header keeps its
//! height.
use super::grid::{View, CELL, HEADER};
use eframe::egui::{self, Color32};

/// The bar's color while hovered, and its drag span's.
const ACTIVE: Color32 = Color32::from_rgb(0xe6, 0xdb, 0x74);
const BAR: f32 = 24.0;
/// Zoom factor of a click; a right click divides by it.
const CLICK: f32 = 3.0 / 2.0;
const WHEEL: f32 = 0.01;
const MIN: f32 = 0.5;
/// A drag this short is no span.
const SHORTEST: f32 = 2.0;

/// The new zoom, after `from`, when the bar was used this frame.
pub fn bar(ui: &mut egui::Ui, view: &mut View, from: f32) -> Option<f32> {
    let (zone, response) = ui.allocate_exact_size(
        egui::vec2(BAR, ui.available_height()),
        egui::Sense::click_and_drag(),
    );
    let hovered = response.hovered();
    let (fill, text) = if hovered {
        (ACTIVE, Color32::BLACK)
    } else {
        (Color32::from_gray(75), Color32::from_gray(220))
    };
    ui.painter().rect_filled(zone.shrink(2.0), 2.0, fill);
    ui.painter().text(
        zone.center(),
        egui::Align2::CENTER_CENTER,
        "zoom",
        egui::FontId::monospace(9.0),
        text,
    );
    let local = |p: egui::Pos2| (p.y - zone.top()).clamp(0.0, zone.height());
    let pointer = response.interact_pointer_pos().map(local);
    if response.drag_started_by(egui::PointerButton::Primary) {
        view.drag = ui.input(|input| input.pointer.press_origin()).map(local);
    }
    let mut fit = None;
    if let (Some(start), Some(end)) = (view.drag, pointer) {
        let span = egui::Rect::from_x_y_ranges(
            zone.x_range(),
            zone.top() + start.min(end)..=zone.top() + start.max(end),
        );
        ui.painter()
            .rect_filled(span, 0.0, ACTIVE.gamma_multiply(0.5));
        if response.drag_stopped() && (start - end).abs() > SHORTEST {
            fit = Some((start, end));
        }
    }
    if response.drag_stopped() {
        view.drag = None;
    }
    let wheel = if hovered {
        ui.input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta.y))
    } else {
        0.0
    };
    // (factor, the height in the view to zoom around, where that content lands)
    let (factor, anchor, target) = match (fit, pointer) {
        (Some((start, end)), _) => (
            zone.height() / (start - end).abs(),
            (start + end) / 2.0,
            zone.height() / 2.0,
        ),
        (None, Some(y)) if response.clicked() => (CLICK, y, y),
        (None, Some(y)) if response.secondary_clicked() => (1.0 / CLICK, y, y),
        _ if wheel != 0.0 => {
            let y = response.hover_pos().map_or(zone.height() / 2.0, local);
            ((wheel * WHEEL).exp(), y, y)
        }
        _ => return None,
    };
    // At most one row fills the view.
    let to = (from * factor).clamp(MIN, (zone.height() / CELL.y).max(MIN));
    let below_header = view.pending.unwrap_or(view.scroll) + anchor - HEADER;
    view.pending = Some((below_header * to / from + HEADER - target).max(0.0));
    Some(to)
}
