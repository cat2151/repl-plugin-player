//! The transport over the overview as cat-smf-editor's timelines show it: the playhead as an
//! orange line, and the loop's span in the A-B repeat row above the tracks. Clicks go to the
//! app, which decides what they do.
use eframe::egui::{self, Color32, Painter, Rect};
use repl_extension_api::tracks::{Click, Tracks};

pub const PLAYHEAD: Color32 = Color32::from_rgb(0xfd, 0x97, 0x1f);
const PLAYHEAD_WIDTH: f32 = 2.0;
pub const REPEAT_HEIGHT: f32 = 24.0;
const REPEAT_GROUND: Color32 = Color32::from_gray(40);
const RANGE: Color32 = Color32::from_rgb(0x66, 0xd9, 0xef);
const RANGE_TINT: f32 = 0.3;

/// Tells the app of `click`.
pub fn click(project: &Tracks, click: Click) {
    let mut clicks = project.clicks.take();
    clicks.push(click);
    project.clicks.set(clicks);
}

/// The playhead at `x` across `rect`, when `x` is in it.
pub fn playhead(painter: &Painter, x: f32, rect: Rect) {
    if rect.x_range().contains(x) {
        let stroke = egui::Stroke::new(PLAYHEAD_WIDTH, PLAYHEAD);
        painter.vline(x, rect.y_range(), stroke);
    }
}

/// The repeat row at the top of `area`, and the rest of `area` below it.
pub fn repeat_area(area: Rect) -> (Rect, Rect) {
    let bottom = (area.top() + REPEAT_HEIGHT).min(area.bottom());
    (area.with_max_y(bottom), area.with_min_y(bottom))
}

/// The repeat row in `rect`, with beat 0 at x `origin` and `scale` px a beat, marking the loop
/// `repeat` in beats. It only shows the loop; the Song pane and the Event List set it.
pub fn repeat(painter: &Painter, rect: Rect, origin: f32, scale: f32, repeat: Option<(f64, f64)>) {
    if !rect.is_positive() {
        return;
    }
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(rect));
    painter.rect_filled(rect, 0.0, REPEAT_GROUND);
    if let Some((a, b)) = repeat.filter(|(a, b)| a < b) {
        let x = |beat: f64| origin + super::axis::x(beat, scale);
        let span = Rect::from_x_y_ranges(x(a)..=x(b), rect.y_range());
        painter.rect_filled(span, 0.0, RANGE.gamma_multiply(RANGE_TINT));
        for (x, label, align) in [
            (span.left(), "A", egui::Align2::LEFT_CENTER),
            (span.right(), "B", egui::Align2::RIGHT_CENTER),
        ] {
            painter.vline(x, rect.y_range(), egui::Stroke::new(1.0, RANGE));
            let at = egui::pos2(x, rect.center().y);
            painter.text(at, align, label, egui::FontId::monospace(12.0), RANGE);
        }
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "A-B repeat",
        egui::FontId::monospace(12.0),
        RANGE,
    );
}
