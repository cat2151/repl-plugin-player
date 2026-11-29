//! Lissajous pane, adapted from cat-plugin-player 82091dc `shared/lissajous_ui.rs`.
//! A stereo vectorscope rotated 45 degrees: same phase is vertical, opposite phase is
//! horizontal, left only is the upper-left diagonal. Both channels share one peak scale.
use eframe::egui;
use repl_extension_api::Frame;

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let samples = crate::audio_input::select(ui, frame)
        .and_then(|audio| audio.lissajous.as_ref())
        .map_or(&[][..], |lissajous| lissajous.samples);
    plot(ui, samples);
}

fn plot(ui: &mut egui::Ui, samples: &[[f32; 2]]) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), ui.available_height().max(100.0)),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, egui::Color32::from_rgb(15, 20, 24));
    let side = (rect.width().min(rect.height()) - 24.0).max(0.0);
    if side == 0.0 {
        return;
    }
    let plot = egui::Rect::from_center_size(rect.center(), egui::vec2(side, side));
    let grid = egui::Stroke::new(1.0_f32, egui::Color32::from_gray(45));
    let grid_point = |stereo| {
        let [x, y] = rotated_point(stereo);
        plot.center() + egui::vec2(x, -y) * side * 0.5
    };
    for fraction in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        painter.line_segment(
            [grid_point([fraction, -1.0]), grid_point([fraction, 1.0])],
            grid,
        );
        painter.line_segment(
            [grid_point([-1.0, fraction]), grid_point([1.0, fraction])],
            grid,
        );
    }
    painter.line_segment([plot.center_top(), plot.center_bottom()], grid);
    painter.line_segment([plot.left_center(), plot.right_center()], grid);
    let font = egui::FontId::proportional(10.0);
    painter.text(
        grid_point([1.0, 0.0]) + egui::vec2(-3.0, -3.0),
        egui::Align2::RIGHT_BOTTOM,
        "L",
        font.clone(),
        egui::Color32::LIGHT_GREEN,
    );
    painter.text(
        grid_point([0.0, 1.0]) + egui::vec2(3.0, -3.0),
        egui::Align2::LEFT_BOTTOM,
        "R",
        font,
        egui::Color32::LIGHT_BLUE,
    );
    let points: Vec<_> = normalized_points(samples)
        .into_iter()
        .map(|[x, y]| plot.center() + egui::vec2(x, -y) * side * 0.46)
        .collect();
    if let Some(point) = points.last() {
        painter.circle_filled(*point, 1.5, egui::Color32::LIGHT_GREEN);
    }
    if points.len() >= 2 {
        painter.add(egui::Shape::line(
            points,
            egui::Stroke::new(1.0_f32, egui::Color32::LIGHT_GREEN),
        ));
    }
}

/// Every sample divided by the largest absolute value of both channels, then rotated.
/// Silence and non-finite values land on the center.
fn normalized_points(samples: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let peak = samples
        .iter()
        .flatten()
        .copied()
        .filter(|v| v.is_finite())
        .map(f32::abs)
        .fold(0.0, f32::max);
    samples
        .iter()
        .map(|s| {
            rotated_point(s.map(|v| {
                if peak > 0.0 && v.is_finite() {
                    v / peak
                } else {
                    0.0
                }
            }))
        })
        .collect()
}

/// A 45-degree rotation, uniformly reduced so that full-scale stereo stays in the plot.
fn rotated_point([left, right]: [f32; 2]) -> [f32; 2] {
    [(right - left) * 0.5, (left + right) * 0.5]
}
