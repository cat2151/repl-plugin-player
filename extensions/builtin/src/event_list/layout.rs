//! Where each row's cells are drawn, and the lines between measures and beats, with
//! cat-smf-editor's sizes.
use super::cell_edit::Column;
use super::cells::{self, Digits, MBT, NOTE};
use super::meter::Meter;
use eframe::egui::{self, Color32, FontId, Rect, Stroke};

/// The color of each beat in the measure, as cat-smf-editor colors beats.
pub const BEAT_COLORS: [Color32; 4] = [
    Color32::from_rgb(0x66, 0xd9, 0xef),
    Color32::from_rgb(0xf9, 0x26, 0x72),
    Color32::from_rgb(0xfd, 0x97, 0x1f),
    Color32::from_rgb(0xa6, 0xe2, 0x2e),
];
/// The line above the first row of the list and of each measure.
const MEASURE_LINE: f32 = 1.5;
/// The line above the first row of each other beat.
const BEAT_LINE: f32 = 0.7;
/// How much the color of a line after the first row is dimmed.
const LINE_DIM: f32 = 0.65;
/// Notes mode: the space between columns, the least width of MBT, and Note, Duration and
/// Velocity's widths.
const NOTES_SPACING: f32 = 4.0;
const MBT_PADDING: f32 = 8.0;
const LEAST_MBT: f32 = 90.0;
const NOTES_WIDTHS: [f32; 3] = [90.0, 70.0, 50.0];
/// Notes mode: the least width of the Note column of a row that is no note-on.
const LEAST_WIDE: f32 = 726.0;

/// Row geometry and text style shared by every row.
pub struct Layout {
    pub width: f32,
    /// A row's height, and from one row's top to the next.
    pub height: f32,
    pub stride: f32,
    /// The height of a cell, which the keyboard behind a row takes.
    pub cell: f32,
    pub raw: bool,
    /// The width of each column of [`cells::HEADERS`].
    pub widths: [f32; 8],
    pub spacing: f32,
    /// The columns of [`cells::HEADERS`] drawn, in order.
    pub columns: &'static [usize],
    pub monospace: FontId,
    pub body: FontId,
    pub text: Color32,
}

impl Layout {
    pub fn new(ui: &egui::Ui, digits: &Digits, raw: bool) -> Self {
        let monospace = egui::TextStyle::Monospace.resolve(ui.style());
        let body = egui::TextStyle::Body.resolve(ui.style());
        let char_width = ui
            .ctx()
            .fonts_mut(|fonts| fonts.glyph_width(&monospace, '0'));
        let chars = |count: usize| count as f32 * char_width;
        let cell = ui.text_style_height(&egui::TextStyle::Body) + 2.0;
        let height = cell.max(ui.spacing().interact_size.y);
        let (widths, spacing) = match raw {
            true => (
                [
                    chars(digits.event),
                    chars(digits.delta),
                    chars(digits.tick),
                    chars(digits.mbt_chars()),
                    chars(digits.raw),
                    chars(4),
                    chars(digits.tick),
                    chars(3),
                ],
                char_width / 2.0,
            ),
            false => {
                let mbt = (chars(digits.mbt_chars()) + MBT_PADDING).max(LEAST_MBT);
                let [note, duration, velocity] = NOTES_WIDTHS;
                (
                    [0.0, 0.0, 0.0, mbt, 0.0, note, duration, velocity],
                    NOTES_SPACING,
                )
            }
        };
        Self {
            width: ui.available_width(),
            height,
            stride: height + ROW_SPACING,
            cell,
            raw,
            widths,
            spacing,
            columns: cells::columns(raw),
            monospace,
            body,
            text: ui.visuals().text_color(),
        }
    }

    /// The left and width of each drawn column of a row at `left`. In Notes mode a `wide`
    /// row (no note-on) has MBT and a Note column taking the rest.
    pub fn cells(&self, left: f32, wide: bool) -> Vec<(usize, f32, f32)> {
        let mut x = left;
        let mut found = vec![];
        for &index in self.columns {
            let width = match (wide && !self.raw, index) {
                (true, NOTE) => (self.width - self.widths[MBT] - self.spacing).max(LEAST_WIDE),
                (true, MBT) => self.widths[MBT],
                (true, _) => continue,
                (false, _) => self.widths[index],
            };
            found.push((index, x, width));
            x += width + self.spacing;
        }
        found
    }

    /// The font of `column`: monospace in Raw mode, and for MBT.
    pub fn font(&self, column: usize) -> FontId {
        match self.raw || column == MBT {
            true => self.monospace.clone(),
            false => self.body.clone(),
        }
    }
}

/// The space between rows.
pub const ROW_SPACING: f32 = 1.0;

/// The part of the row `rect` where `column` is drawn; none when it is not shown.
pub fn cell_rect(rect: Rect, layout: &Layout, column: Column) -> Option<Rect> {
    let index = column.index();
    let cells = layout.cells(rect.left(), false);
    let (_, left, width) = cells.into_iter().find(|(shown, _, _)| *shown == index)?;
    Some(Rect::from_x_y_ranges(left..=left + width, rect.y_range()))
}

/// The line drawn on top of a row at `tick` after a row at `previous`: on the first row and
/// where a measure starts, thick; where a beat starts, thin; in the beat's color, dimmed after
/// the first row. None inside a beat.
pub fn boundary(meter: &Meter, tick: i64, previous: Option<i64>) -> Option<Stroke> {
    let current = meter.position(tick);
    let color = beat_color(current.beat);
    let Some(previous) = previous.map(|tick| meter.position(tick)) else {
        return Some(Stroke::new(MEASURE_LINE, color));
    };
    if current.measure != previous.measure {
        Some(Stroke::new(MEASURE_LINE, color.gamma_multiply(LINE_DIM)))
    } else if current.beat != previous.beat {
        Some(Stroke::new(BEAT_LINE, color.gamma_multiply(LINE_DIM)))
    } else {
        None
    }
}

/// The line on top of a row with no event at the start of `beat` (from 0).
pub fn rest_boundary(beat: i64) -> Stroke {
    let width = match beat {
        0 => MEASURE_LINE,
        _ => BEAT_LINE,
    };
    Stroke::new(width, beat_color(beat).gamma_multiply(LINE_DIM))
}

/// The color of `beat` (from 0) of a measure.
pub fn beat_color(beat: i64) -> Color32 {
    BEAT_COLORS[beat.rem_euclid(4) as usize]
}
