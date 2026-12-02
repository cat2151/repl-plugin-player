use super::{
    audio_comparison,
    spectrum_comparison::{BLUE, ORANGE},
};
use eframe::egui::{
    epaint::Mesh, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, Ui, Vec2,
};
use repl_extension_api::{audio::GAIN_COLUMNS, Frame};

const FLOOR_DB: f32 = -60.0;
const CEILING_DB: f32 = 12.0;
const COMMON: Color32 = Color32::from_gray(145);

pub fn show(ui: &mut Ui, frame: &Frame) {
    let columns = audio_comparison::select(ui, frame).map_or(&[][..], |frame| &frame.gain);
    plot(ui, columns, ui.available_size());
}

pub(super) fn plot(ui: &mut Ui, columns: &[[f32; 2]], size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgb(15, 20, 24));
    let plot = Rect::from_min_max(rect.min + vec2(37.0, 7.0), rect.max - vec2(8.0, 6.0));
    if !plot.is_positive() {
        return;
    }
    let y = |db: f32| {
        plot.bottom()
            - (db.clamp(FLOOR_DB, CEILING_DB) - FLOOR_DB) / (CEILING_DB - FLOOR_DB) * plot.height()
    };
    let font = FontId::proportional(10.0);
    painter.text(
        rect.min + vec2(2.0, 0.0),
        Align2::LEFT_TOP,
        "dBFS",
        font.clone(),
        Color32::GRAY,
    );
    let width = plot.width() / GAIN_COLUMNS as f32;
    let x = |age: usize| plot.right() - age as f32 * width;
    // Thin egui rectangles can become antialiased vertical strokes. Use filled
    // quads with shared boundaries so consecutive bars have no dark seams.
    let mut bars = Mesh::default();
    for (age, &[pre, post]) in columns.iter().rev().take(GAIN_COLUMNS).enumerate() {
        let (left, right) = (x(age + 1), x(age));
        let (pre, post) = (y(pre), y(post));
        let (upper, lower) = (pre.min(post), pre.max(post));
        if lower < plot.bottom() {
            bars.add_colored_rect(
                Rect::from_min_max(pos2(left, lower), pos2(right, plot.bottom())),
                COMMON,
            );
        }
        if upper < lower {
            bars.add_colored_rect(
                Rect::from_min_max(pos2(left, upper), pos2(right, lower)),
                if post < pre { ORANGE } else { BLUE },
            );
        }
    }
    painter.with_clip_rect(plot).add(Shape::mesh(bars));
    for db in [0, -24, -48] {
        let y = y(db as f32);
        painter.hline(
            plot.x_range(),
            y,
            Stroke::new(1.0, Color32::from_white_alpha(46)),
        );
        if y - plot.top() >= 10.0 {
            painter.text(
                pos2(plot.left() - 4.0, y),
                Align2::RIGHT_CENTER,
                db.to_string(),
                font.clone(),
                Color32::GRAY,
            );
        }
    }
}
