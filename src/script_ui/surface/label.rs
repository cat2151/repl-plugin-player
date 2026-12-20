//! The lines of text at the top left of a region.
use eframe::egui::{self, Color32, FontId, Rect, Rgba, text::LayoutJob, text::TextWrapping};

const FONT: FontId = FontId::proportional(11.0);
const INSET: f32 = 4.0;
const OUTLINE: [egui::Vec2; 4] = [
    egui::vec2(-1.0, -1.0),
    egui::vec2(1.0, -1.0),
    egui::vec2(-1.0, 1.0),
    egui::vec2(1.0, 1.0),
];
/// The luminance at which black and white contrast equally with a background (WCAG 2).
const EQUAL_CONTRAST: f32 = 0.179;

/// A line too wide for `rect` loses its end. When the lines are too many, those after the
/// first go: a label names the general first and the specific last. `outlined` is for text over
/// more than `background`: an image, whose brightness varies below one line, or a pulse, which
/// would otherwise flip the color of the text.
pub(super) fn draw(
    ui: &egui::Ui,
    rect: Rect,
    background: Color32,
    outlined: bool,
    lines: &[String],
) {
    let area = rect.shrink(INSET);
    let row = ui.fonts_mut(|fonts| fonts.row_height(&FONT));
    let rows = (area.height() / row) as usize;
    if rows == 0 || area.width() <= 0.0 {
        return;
    }
    let color = text_color(background);
    let outline = if color == Color32::BLACK {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let tail = (lines.len() + 1).saturating_sub(rows).max(1);
    let kept = lines.iter().take(1).chain(lines.iter().skip(tail));
    for (index, line) in kept.take(rows).enumerate() {
        let mut job = LayoutJob::simple_singleline(line.clone(), FONT, color);
        job.wrap = TextWrapping::truncate_at_width(area.width());
        let at = area.min + egui::vec2(0.0, index as f32 * row);
        let galley = painter.layout_job(job);
        if outlined {
            for offset in OUTLINE {
                painter.galley_with_override_text_color(at + offset, galley.clone(), outline);
            }
        }
        painter.galley(at, galley, color);
    }
}

fn text_color(background: Color32) -> Color32 {
    let linear = Rgba::from(background);
    let luminance = 0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b();
    if luminance > EQUAL_CONTRAST {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

#[cfg(test)]
mod tests;
