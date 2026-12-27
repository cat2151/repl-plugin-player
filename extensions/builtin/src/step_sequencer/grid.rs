//! The grid: a label per row, a cell per step, notes as unbroken bands, the cursor, beat
//! lines, the tonic's octave lines and the playing step's line.
use super::{gesture, push, zoom, ORANGE};
use eframe::egui::{self, Color32, Rect, Stroke};
use repl_extension_api::step_sequencer::{Action, Cell, Grid, RowSet, StepSequencerPane};

/// The label column's width for note names; names of sounds widen it up to `LABEL_MAX`.
pub(crate) const LABEL: f32 = 44.0;
pub(crate) const LABEL_MAX: f32 = 140.0;
pub(crate) const LABEL_INSET: f32 = 4.0;
pub(crate) const LABEL_FONT: f32 = 12.0;
pub const HEADER: f32 = 24.0;
pub const CELL: egui::Vec2 = egui::vec2(22.0, 18.0);
pub(crate) const GAP: f32 = 3.0;
/// A note whose start and end are on the step grid.
pub(crate) const NOTE: Color32 = Color32::from_rgb(166, 226, 46);
/// A note whose start or end is off the step grid (MML or recorded input).
pub(crate) const OFF_GRID: Color32 = Color32::from_rgb(230, 150, 60);
pub(crate) const HEAD: Stroke = Stroke {
    width: 2.0,
    color: Color32::from_gray(16),
};
pub(crate) const BEAT: Stroke = Stroke {
    width: 2.0,
    color: Color32::from_gray(150),
};
/// How far an empty cell outside its step's harmony darkens.
pub(crate) const OUTSIDE: f32 = 0.6;
/// How far a black key's label and empty cells darken.
pub(crate) const BLACK_KEY: f32 = 0.35;
/// Column headers need this width for their numbers.
pub(crate) const HEADER_WIDTH: f32 = 16.0;

/// Left edge of `step`'s cell from the grid's left past a `label` wide column; a gap opens
/// every four steps.
fn x(label: f32, step: usize) -> f32 {
    label + step as f32 * CELL.x + (step / 4 + 1) as f32 * GAP
}

/// Where the grid is drawn this frame.
pub struct Geometry {
    pub rect: Rect,
    pub clip: Rect,
    pub row_h: f32,
    /// The label column's width.
    label: f32,
}

impl Geometry {
    /// Left edge of `step`'s cell.
    pub fn left(&self, step: usize) -> f32 {
        self.rect.left() + x(self.label, step)
    }

    /// The label of `row`.
    fn label(&self, row: usize) -> Rect {
        let band = self.cell(row, 0);
        let left = self.rect.left();
        Rect::from_x_y_ranges(left..=left + self.label - GAP, band.y_range())
    }

    /// The cell of `row` and `step`, inset by a pixel.
    pub fn cell(&self, row: usize, step: usize) -> Rect {
        let top = self.rect.top() + HEADER + row as f32 * self.row_h;
        let left = self.left(step);
        Rect::from_min_max(
            egui::pos2(left + 1.0, top + 1.0),
            egui::pos2(left + CELL.x - 1.0, top + self.row_h - 1.0),
        )
    }
}

/// What the grid remembers between frames, by pane.
#[derive(Clone, Default)]
pub struct View {
    /// The vertical scroll last frame, and the one the next frame takes after a zoom.
    pub scroll: f32,
    pub pending: Option<f32>,
    /// Where a drag on the zoom bar started, from the bar's top.
    pub drag: Option<f32>,
    /// The row set the rows were last centered for, listed rows being one of their own.
    centered: Option<Option<RowSet>>,
    /// The cursor's row among the rows, and its pitch and step, last frame.
    cursor: Option<(usize, (u8, usize))>,
}

/// Wide enough for the longest label, within the column's limits.
pub(crate) fn label_width(ui: &egui::Ui, grid: &Grid) -> f32 {
    let font = egui::FontId::proportional(LABEL_FONT);
    let width = |label: &str| {
        let galley =
            (ui.painter()).layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER);
        galley.size().x
    };
    let widest = grid.rows.iter().map(|row| width(&row.label));
    // The label's fill ends a gap before the first cell.
    (widest.fold(0.0, f32::max) + 2.0 * LABEL_INSET + GAP)
        .ceil()
        .clamp(LABEL, LABEL_MAX)
}

pub fn show(ui: &mut egui::Ui, pane: &StepSequencerPane, grid: &Grid, focused: bool) {
    let id = pane.focus.with("view");
    let mut view: View = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let row_h = CELL.y * pane.zoom;
    ui.horizontal_top(|ui| {
        // A zoom's offset waits for the frame that draws rows at the new height.
        let applied = view.pending.take();
        if let Some(y) = applied {
            view.scroll = y;
        }
        if let Some(zoom) = zoom::bar(ui, &mut view, pane.zoom) {
            push(pane, Action::Zoom(zoom));
        }
        let mut area = egui::ScrollArea::both()
            .id_salt("step-sequencer-grid")
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            })
            .animated(false)
            .auto_shrink([false, false])
            .max_height(ui.available_height());
        if let Some(y) = applied {
            area = area.vertical_scroll_offset(y);
        }
        let scroll = area.show(ui, |ui| {
            let label = label_width(ui, grid);
            let size = egui::vec2(
                x(label, grid.steps),
                HEADER + grid.rows.len() as f32 * row_h,
            );
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
            let geometry = Geometry {
                rect,
                clip: ui.clip_rect(),
                row_h,
                label,
            };
            gesture::interact(ui, &response, pane, grid, &geometry);
            paint(ui, grid, &geometry, focused);
            reveal(ui, pane, grid, &geometry, &mut view);
            click(&response, pane, grid, &geometry);
            name_hovered(ui, response, grid, &geometry);
        });
        view.scroll = scroll.state.clamped_offset().y;
    });
    ui.data_mut(|data| data.insert_temp(id, view));
}

/// Centers the rows of the clip's notes when the grid opens or its row set changes, and
/// otherwise keeps the cursor's cell in view when it moves, or its row does among other rows.
fn reveal(ui: &egui::Ui, pane: &StepSequencerPane, grid: &Grid, at: &Geometry, view: &mut View) {
    let Some(row) = grid.rows.iter().position(|r| r.pitch == grid.cursor.0) else {
        return;
    };
    let mut target = at.cell(row, grid.cursor.1.min(grid.steps.saturating_sub(1)));
    let center = view.centered != Some(pane.rows);
    if center {
        view.centered = Some(pane.rows);
        if let Some((top, bottom)) = grid.spread {
            target.min.y = at.cell(top, 0).top();
            target.max.y = at.cell(bottom, 0).bottom();
        }
        ui.scroll_to_rect(target.expand(2.0), Some(egui::Align::Center));
    } else if view.cursor != Some((row, grid.cursor)) {
        ui.scroll_to_rect(target.expand(2.0), None);
    }
    view.cursor = Some((row, grid.cursor));
}

/// A click on a cell toggles it there; on a row's label it sounds the row's pitch.
fn click(response: &egui::Response, pane: &StepSequencerPane, grid: &Grid, at: &Geometry) {
    let Some(pos) = response
        .clicked()
        .then(|| response.interact_pointer_pos())
        .flatten()
    else {
        return;
    };
    let row = ((pos.y - at.rect.top() - HEADER) / at.row_h).floor();
    let Some(pitch) = (row >= 0.0)
        .then(|| grid.rows.get(row as usize))
        .flatten()
        .map(|r| r.pitch)
    else {
        return;
    };
    if pos.x < at.label(row as usize).right() {
        push(pane, Action::Listen(pitch));
        return;
    }
    let step = (0..grid.steps).find(|&step| {
        let cell = at.cell(0, step);
        (cell.left() - 1.0..=cell.right() + 1.0).contains(&pos.x)
    });
    if let Some(step) = step {
        push(pane, Action::Click { pitch, step });
    }
}

/// The label of `row` on one line, cut to its place.
fn label(ui: &egui::Ui, grid: &Grid, at: &Geometry, row: usize) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(
        grid.rows[row].label.clone(),
        egui::FontId::proportional(LABEL_FONT * (at.row_h / CELL.y).min(1.0)),
        ui.visuals().text_color(),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(at.label(row).width() - LABEL_INSET);
    ui.painter().layout_job(job)
}

/// The whole name of the row whose cut label the pointer is on.
fn name_hovered(ui: &egui::Ui, response: egui::Response, grid: &Grid, at: &Geometry) {
    let Some(pos) = response.hover_pos() else {
        return;
    };
    let hovered = (0..grid.rows.len()).find(|&row| at.label(row).contains(pos));
    if let Some(row) = hovered.filter(|&row| label(ui, grid, at, row).elided) {
        response.on_hover_text_at_pointer(&grid.rows[row].label);
    }
}

/// The cursor's frame: blinking between orange and white with focus, plain orange without.
pub(crate) fn cursor_stroke(ctx: &egui::Context, focused: bool) -> Stroke {
    if !focused {
        return Stroke::new(2.0, ORANGE);
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(33));
    let phase = (ctx.input(|input| input.time) / 0.7).fract();
    let blend = (0.5 - 0.5 * (phase * std::f64::consts::TAU).cos()) as f32;
    Stroke::new(3.0, ORANGE.lerp_to_gamma(Color32::WHITE, blend))
}

fn paint(ui: &egui::Ui, grid: &Grid, at: &Geometry, focused: bool) {
    let painter = ui.painter();
    let rect = at.rect;
    let cursor = cursor_stroke(ui.ctx(), focused);
    for (row, lane) in grid.rows.iter().enumerate() {
        let band = at.cell(row, 0);
        if band.bottom() < at.clip.top() || band.top() > at.clip.bottom() {
            continue;
        }
        let place = at.label(row);
        let mut empty = ui.visuals().widgets.inactive.bg_fill;
        if lane.black {
            empty = empty.lerp_to_gamma(Color32::BLACK, BLACK_KEY);
        }
        painter.rect_filled(place, 2.0, empty);
        let text = label(ui, grid, at, row);
        let left = place.left_center() + egui::vec2(LABEL_INSET, -text.size().y / 2.0);
        painter.galley(left, text, ui.visuals().text_color());
        for (step, &kind) in lane.cells.iter().enumerate() {
            let mut cell = at.cell(row, step);
            let fill = match kind {
                Cell::Empty if lane.outside.get(step) == Some(&true) => {
                    empty.lerp_to_gamma(Color32::BLACK, OUTSIDE)
                }
                Cell::Empty => empty,
                Cell::Head { aligned: true } | Cell::Continuation { aligned: true } => NOTE,
                _ => OFF_GRID,
            };
            if matches!(kind, Cell::Continuation { .. }) && step > 0 {
                // One note is one unbroken band across the cells it covers.
                cell.min.x = at.cell(row, step - 1).right();
            }
            painter.rect_filled(cell, 0.0, fill);
            if matches!(kind, Cell::Head { .. }) {
                painter.line_segment([cell.left_top(), cell.left_bottom()], HEAD);
            }
            if (lane.pitch, step) == grid.cursor {
                let frame = at.cell(row, step);
                painter.rect_stroke(frame, 2.0, cursor, egui::StrokeKind::Inside);
                if focused {
                    let inner = Stroke::new(1.0, Color32::from_gray(24));
                    let inside = frame.shrink(cursor.width);
                    painter.rect_stroke(inside, 2.0, inner, egui::StrokeKind::Inside);
                }
            }
        }
        if Some(lane.pitch % 12) == grid.tonic {
            // Each octave of rows starts at the tonic; the line is its floor.
            let y = band.bottom() + 0.5;
            let stroke = Stroke::new(1.5, ui.visuals().strong_text_color());
            painter.hline(rect.x_range(), y, stroke);
        }
    }
    for step in 0..grid.steps {
        let left = at.left(step);
        if CELL.x >= HEADER_WIDTH {
            let header =
                Rect::from_min_size(egui::pos2(left, rect.top()), egui::vec2(CELL.x, HEADER));
            painter.text(
                header.center(),
                egui::Align2::CENTER_CENTER,
                (step + 1).to_string(),
                egui::TextStyle::Body.resolve(ui.style()),
                ui.visuals().text_color(),
            );
        }
        if step % 4 == 0 {
            painter.vline(left - GAP / 2.0, rect.y_range(), BEAT);
        }
    }
    if let Some(step) = grid.playing.filter(|&step| step < grid.steps) {
        // The playing column is one line through its middle, not a frame.
        let x = at.left(step) + CELL.x / 2.0;
        let top = (rect.top() + HEADER).max(at.clip.top());
        let bottom = rect.bottom().min(at.clip.bottom());
        painter.vline(x, top..=bottom, Stroke::new(2.0, ORANGE));
    }
}
