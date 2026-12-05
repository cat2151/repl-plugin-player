//! One placement drawn as cat-smf-editor draws one: a single frame across the measures it
//! covers, faint bar lines between them, its name at the top left and its track's color as
//! the ground, so a long pattern reads apart from repeats of a short one.
use crate::pattern_card;
use eframe::egui;
use repl_extension_api::{clips::Track, pattern_song::PatternEntry};

/// A placement's measures as they are laid out from the left; [`Block::finish`] draws its
/// frame once the lane moves past it.
pub struct Block<'a> {
    pub placement: u64,
    pattern: &'a PatternEntry,
    rect: egui::Rect,
    bars: Vec<f32>,
    /// Where the ground goes, below the notes drawn after it.
    ground: egui::layers::ShapeIdx,
    opacity: f32,
}

impl<'a> Block<'a> {
    /// Keeps the ground's place below the measures drawn next.
    pub fn begin(
        ui: &egui::Ui,
        placement: u64,
        pattern: &'a PatternEntry,
        rect: egui::Rect,
        opacity: f32,
    ) -> Self {
        Self {
            placement,
            pattern,
            rect,
            bars: Vec::new(),
            ground: ui.painter().add(egui::Shape::Noop),
            opacity,
        }
    }

    /// Adds the measure in `rect` and draws its notes: measure `k` of the pattern.
    pub fn extend(&mut self, ui: &egui::Ui, tracks: &[Track], rect: egui::Rect, k: u32) {
        if rect.center().x > self.rect.right() {
            self.bars.push((self.rect.right() + rect.left()) / 2.0);
        }
        self.rect = self.rect.union(rect);
        let mut painter = ui.painter_at(rect);
        painter.multiply_opacity(self.opacity);
        pattern_card::measure_notes(ui, &painter, rect, tracks, self.pattern, (k, k + 1));
    }

    pub fn finish(self, ui: &egui::Ui, tracks: &[Track]) {
        let v = ui.visuals();
        let mut painter = ui.painter_at(self.rect);
        painter.multiply_opacity(self.opacity);
        let fill = pattern_card::ground(ui, tracks, self.pattern);
        let ground = egui::Shape::rect_filled(self.rect, 3.0, fill);
        painter.set(self.ground, ground);
        let bar = v.widgets.noninteractive.bg_stroke.color.gamma_multiply(0.5);
        for x in self.bars {
            let y = self.rect.y_range().shrink(4.0);
            painter.vline(x, y, egui::Stroke::new(1.0, bar));
        }
        let frame = egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color);
        painter.rect_stroke(self.rect, 3.0, frame, egui::StrokeKind::Inside);
        pattern_card::name_tag(ui, &painter, self.rect, &self.pattern.name);
    }
}
