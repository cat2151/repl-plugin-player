//! The grid of every measure: a cell per step, notes as unbroken bands, the cursor, beat
//! lines, stronger lines between measures, the tonic's octave lines and the playing step's
//! line. It scrolls both ways; the row names stay at the left while it scrolls sideways.
use super::{gesture, push};
use crate::step_sequencer::{
    grid::{
        cursor_stroke, label_width, View as BarView, BEAT, BLACK_KEY, CELL, GAP, HEAD, HEADER,
        HEADER_WIDTH, LABEL_FONT, LABEL_INSET, NOTE, OFF_GRID, OUTSIDE,
    },
    zoom, ORANGE,
};
use eframe::egui::{self, Color32, Rect, Stroke};
use repl_extension_api::{
    pattern_sequencer::{Action, PatternSequencerPane},
    step_sequencer::{Cell, Grid, RowSet},
};

/// The line where a measure starts.
pub const BAR: Stroke = Stroke {
    width: 3.0,
    color: Color32::from_gray(235),
};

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
    /// The name column's width.
    pub label: f32,
}

impl Geometry {
    /// Left edge of `step`'s cell.
    pub fn left(&self, step: usize) -> f32 {
        self.rect.left() + x(self.label, step)
    }

    /// The right edge of the names, which stay at the view's left.
    pub fn names_right(&self) -> f32 {
        self.clip.left().max(self.rect.left()) + self.label - GAP
    }

    /// The name of `row`.
    fn name(&self, row: usize) -> Rect {
        let band = self.cell(row, 0);
        let left = self.clip.left().max(self.rect.left());
        Rect::from_x_y_ranges(left..=self.names_right(), band.y_range())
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
struct View {
    bar: BarView,
    /// The pattern and row set the rows were last centered for.
    centered: Option<(String, RowSet)>,
    /// The cursor's row among the rows, and its pitch and step, last frame.
    cursor: Option<(usize, (u8, usize))>,
}

pub fn show(ui: &mut egui::Ui, pane: &PatternSequencerPane, grid: &Grid, focused: bool) {
    let id = pane.focus.with("view");
    let mut view: View = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let row_h = CELL.y * pane.zoom;
    ui.horizontal_top(|ui| {
        // A zoom's offset waits for the frame that draws rows at the new height.
        let applied = view.bar.pending.take();
        if let Some(y) = applied {
            view.bar.scroll = y;
        }
        if let Some(zoom) = zoom::bar(ui, &mut view.bar, pane.zoom) {
            push(pane, Action::Zoom(zoom));
        }
        let mut area = egui::ScrollArea::both()
            .id_salt("pattern-sequencer-grid")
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
            paint(ui, grid, pane.bars, &geometry, focused);
            names(ui, grid, &geometry);
            reveal(ui, pane, grid, &geometry, &mut view);
            click(&response, pane, grid, &geometry);
        });
        view.bar.scroll = scroll.state.clamped_offset().y;
    });
    ui.data_mut(|data| data.insert_temp(id, view));
}

/// Centers the rows of the pattern's notes when a pattern opens or the row set changes, and
/// otherwise keeps the cursor's cell in view, clear of the names, when it moves.
fn reveal(ui: &egui::Ui, pane: &PatternSequencerPane, grid: &Grid, at: &Geometry, view: &mut View) {
    let Some(row) = grid.rows.iter().position(|r| r.pitch == grid.cursor.0) else {
        return;
    };
    let mut target = at.cell(row, grid.cursor.1.min(grid.steps.saturating_sub(1)));
    target.min.x -= at.label;
    let shown = Some((pane.pattern.to_owned(), pane.rows));
    if view.centered != shown {
        view.centered = shown;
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

/// A click on a cell toggles it there; on a row's name it sounds the row's pitch.
fn click(response: &egui::Response, pane: &PatternSequencerPane, grid: &Grid, at: &Geometry) {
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
    if pos.x < at.names_right() + GAP {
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

/// The first step of the measure `step` is in.
fn bar_of(bars: &[usize], step: usize) -> usize {
    let index = bars.partition_point(|&bar| bar <= step);
    index.checked_sub(1).map_or(0, |i| bars[i])
}

fn paint(ui: &egui::Ui, grid: &Grid, bars: &[usize], at: &Geometry, focused: bool) {
    let painter = ui.painter();
    let rect = at.rect;
    let cursor = cursor_stroke(ui.ctx(), focused);
    let base = ui.visuals().widgets.inactive.bg_fill;
    for (row, lane) in grid.rows.iter().enumerate() {
        let band = at.cell(row, 0);
        if band.bottom() < at.clip.top() || band.top() > at.clip.bottom() {
            continue;
        }
        let empty = match lane.black {
            true => base.lerp_to_gamma(Color32::BLACK, BLACK_KEY),
            false => base,
        };
        for (step, &kind) in lane.cells.iter().enumerate() {
            let mut cell = at.cell(row, step);
            if cell.right() < at.clip.left() || cell.left() > at.clip.right() {
                continue;
            }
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
        let bar = bar_of(bars, step);
        if CELL.x >= HEADER_WIDTH {
            let header =
                Rect::from_min_size(egui::pos2(left, rect.top()), egui::vec2(CELL.x, HEADER));
            painter.text(
                header.center(),
                egui::Align2::CENTER_CENTER,
                (step - bar + 1).to_string(),
                egui::TextStyle::Body.resolve(ui.style()),
                ui.visuals().text_color(),
            );
        }
        if step == bar {
            painter.vline(left - GAP / 2.0, rect.y_range(), BAR);
        } else if (step - bar).is_multiple_of(4) {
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

/// The row names over the grid's left edge, so they stay while it scrolls sideways.
fn names(ui: &egui::Ui, grid: &Grid, at: &Geometry) {
    let painter = ui.painter();
    let column = Rect::from_x_y_ranges(
        at.clip.left().max(at.rect.left())..=at.names_right() + GAP,
        at.rect.y_range(),
    );
    painter.rect_filled(column, 0.0, ui.visuals().panel_fill);
    let base = ui.visuals().widgets.inactive.bg_fill;
    for (row, lane) in grid.rows.iter().enumerate() {
        let place = at.name(row);
        if place.bottom() < at.clip.top() || place.top() > at.clip.bottom() {
            continue;
        }
        let fill = match lane.black {
            true => base.lerp_to_gamma(Color32::BLACK, BLACK_KEY),
            false => base,
        };
        painter.rect_filled(place, 2.0, fill);
        let mut job = egui::text::LayoutJob::simple_singleline(
            lane.label.clone(),
            egui::FontId::proportional(LABEL_FONT * (at.row_h / CELL.y).min(1.0)),
            ui.visuals().text_color(),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(place.width() - LABEL_INSET);
        let text = painter.layout_job(job);
        let left = place.left_center() + egui::vec2(LABEL_INSET, -text.size().y / 2.0);
        painter.galley(left, text, ui.visuals().text_color());
    }
}
