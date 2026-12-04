//! How a row and what lies over the rows are painted, as cat-smf-editor paints its event list.
use super::cells::{DURATION, MBT, NOTE};
use super::layout::Layout;
use eframe::egui::{self, text::LayoutJob, Align2, Color32, Rect, Stroke};

/// The text and outline of the cursor's row, the playing row's lines, the range selected
/// and the repeat.
const CURSOR: Color32 = Color32::LIGHT_BLUE;
const CURSOR_LINE: f32 = 1.0;
const PLAYING: Color32 = Color32::LIGHT_GREEN;
const PLAYING_BOTTOM: f32 = 2.5;
const PLAYING_LEFT: f32 = 4.0;
const PLAYING_INSET: f32 = 2.0;
const SELECTED: Color32 = Color32::from_rgba_unmultiplied_const(102, 217, 239, 45);
const REPEAT: Color32 = Color32::from_rgb(0x66, 0xd9, 0xef);
const REPEAT_FILL: f32 = 0.18;
const REPEAT_LABEL: f32 = 12.0;
const REPEAT_INSET: f32 = 4.0;
/// A Duration of a note still sounding at the next note-on.
const CAUTION: Color32 = Color32::from_rgb(0xe6, 0xdb, 0x74);
/// A note's name and key without a key signature.
const NOTE_COLOR: Color32 = Color32::from_gray(150);
/// How much a beat number on a row after the beat's first is dimmed.
const BEAT_HEAD_DIM: f32 = 0.55;
/// The keyboard behind a row of note-ons.
const KEYBOARD_WIDTH: f32 = 500.0;
const LIT: f32 = 0.35;
/// `Color32::from_white_alpha(5)`.
const UNLIT_WHITE: Color32 = Color32::from_rgba_premultiplied(5, 5, 5, 5);
const KEY_OUTLINE: Color32 = Color32::from_rgb(0x27, 0x28, 0x22);
const KEY_OUTLINE_WIDTH: f32 = 2.0;
const BLACK_HEIGHT: f32 = 0.6;
const BLACK_HALF: f32 = 0.325;

/// What a row shows beyond its text.
#[derive(Default)]
pub struct RowStyle {
    /// The cursor's row.
    pub selected: bool,
    pub playing: bool,
    /// The line on top of the row.
    pub boundary: Option<Stroke>,
    /// The color of MBT's beat number; none for the text color.
    pub beat: Option<Color32>,
    /// Notes mode: a row that is no note-on, whose Note column takes the rest.
    pub wide: bool,
    /// The Note column holds a note's name.
    pub note: bool,
    /// The Duration is a note still sounding at the next note-on.
    pub caution: bool,
    /// The keys sounded behind the row, each with whether it is the cursor's.
    pub keys: Vec<(u8, bool)>,
    /// The lowest and highest key of the keyboard.
    pub range: Option<(u8, u8)>,
}

/// The color of MBT's beat number on a row with `boundary`, or one at the tick of the first
/// row of its beat (`beat_head`).
pub fn beat_number(color: Color32, boundary: bool, beat_head: bool) -> Option<Color32> {
    match (boundary, beat_head) {
        (true, _) => Some(color),
        (false, true) => {
            let dim = |channel: u8| (f32::from(channel) * BEAT_HEAD_DIM) as u8;
            Some(Color32::from_rgb(
                dim(color.r()),
                dim(color.g()),
                dim(color.b()),
            ))
        }
        (false, false) => None,
    }
}

pub fn draw_row(
    ui: &mut egui::Ui,
    cells: &[String; 8],
    layout: &Layout,
    style: &RowStyle,
    sense: egui::Sense,
) -> egui::Response {
    let size = egui::vec2(layout.width, layout.height);
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if let (false, Some(range)) = (style.keys.is_empty(), style.range) {
        let keyboard = Rect::from_min_size(rect.min, egui::vec2(KEYBOARD_WIDTH, layout.cell));
        paint_keys(ui, keyboard, &style.keys, range, style.playing);
    }
    for (index, left, width) in layout.cells(rect.left(), style.wide) {
        let text = &cells[index];
        if text.is_empty() {
            continue;
        }
        let plain = match style.selected {
            true => CURSOR,
            false => layout.text,
        };
        let color = match index {
            DURATION if style.caution => CAUTION,
            NOTE if style.note => NOTE_COLOR,
            _ => plain,
        };
        let font = layout.font(index);
        let mut job = match index {
            MBT => mbt_job(text, font, layout.text, style.beat),
            _ => LayoutJob::simple_singleline(text.clone(), font, color),
        };
        job.wrap = egui::text::TextWrapping::truncate_at_width(width);
        let galley = ui.painter().layout_job(job);
        let cell = Rect::from_x_y_ranges(left..=left + width, rect.y_range());
        let top = cell.center().y - galley.size().y / 2.0;
        let painter = ui.painter().with_clip_rect(cell.intersect(ui.clip_rect()));
        painter.galley(egui::pos2(left, top), galley, color);
    }
    if let Some(stroke) = style.boundary {
        ui.painter().hline(rect.x_range(), rect.top(), stroke);
    }
    if style.playing {
        let bottom = Stroke::new(PLAYING_BOTTOM, PLAYING);
        ui.painter().hline(rect.x_range(), rect.bottom(), bottom);
        let left = Stroke::new(PLAYING_LEFT, PLAYING);
        ui.painter()
            .vline(rect.left() + PLAYING_INSET, rect.y_range(), left);
    }
    if style.selected {
        let outline = Stroke::new(CURSOR_LINE, CURSOR);
        ui.painter()
            .rect_stroke(rect, 0.0, outline, egui::StrokeKind::Inside);
    }
    response
}

/// MBT with only the beat number in `beat`; the cursor's color does not apply.
fn mbt_job(text: &str, font: egui::FontId, plain: Color32, beat: Option<Color32>) -> LayoutJob {
    let start = text.find(':').map_or(text.len(), |at| at + 1);
    let end = text[start..].find(':').map_or(text.len(), |at| start + at);
    let mut job = LayoutJob::default();
    for (part, color) in [
        (&text[..start], plain),
        (&text[start..end], beat.unwrap_or(plain)),
        (&text[end..], plain),
    ] {
        job.append(part, 0.0, egui::TextFormat::simple(font.clone(), color));
    }
    job
}

/// The cursor between rows, at the top of the row `rect`, where no row has its tick.
pub fn gap_mark(ui: &egui::Ui, x: egui::Rangef, y: f32) {
    const HEIGHT: f32 = 3.0;
    let mark = Rect::from_x_y_ranges(x, y - HEIGHT / 2.0..=y + HEIGHT / 2.0);
    ui.painter().rect_filled(mark, 0.0, CURSOR);
}

/// The rows from `top` to `bottom` (each a y) selected.
pub fn selection(ui: &egui::Ui, x: egui::Rangef, top: f32, bottom: f32) {
    let rect = Rect::from_x_y_ranges(x, top..=bottom);
    ui.painter().rect_filled(rect, 0.0, SELECTED);
}

/// The repeat from the row at y `a` to the one at `b`, with its `A` and `B` lines.
pub fn repeat(ui: &egui::Ui, x: egui::Rangef, a: f32, b: f32) {
    let rect = Rect::from_x_y_ranges(x, a..=b);
    ui.painter()
        .rect_filled(rect, 0.0, REPEAT.gamma_multiply(REPEAT_FILL));
    for (y, label) in [(a, "A"), (b, "B")] {
        ui.painter().hline(x, y, Stroke::new(1.0, REPEAT));
        ui.painter().text(
            egui::pos2(x.max - REPEAT_INSET, y),
            Align2::RIGHT_TOP,
            label,
            egui::FontId::monospace(REPEAT_LABEL),
            REPEAT,
        );
    }
}

/// A dark keyboard over `range` in `rect`, the `keys` lit in the note color, dimmed unless
/// `playing`; the cursor's key outlined.
fn paint_keys(ui: &egui::Ui, rect: Rect, keys: &[(u8, bool)], range: (u8, u8), playing: bool) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let lit = |note: u8| keys.iter().any(|(key, _)| *key == note);
    for is_black in [false, true] {
        for note in range.0..=range.1 {
            if black(note) != is_black {
                continue;
            }
            let mut key = key_rect(rect, range, note);
            if !is_black {
                key.max.x -= 0.5;
            }
            let fill = match (lit(note), is_black) {
                (true, _) if playing => NOTE_COLOR,
                (true, _) => NOTE_COLOR.gamma_multiply(LIT),
                (false, true) => Color32::BLACK,
                (false, false) => UNLIT_WHITE,
            };
            painter.rect_filled(key, 0.0, fill);
        }
    }
    for (key, _) in keys.iter().filter(|(_, cursor)| *cursor) {
        let outline = Stroke::new(KEY_OUTLINE_WIDTH, KEY_OUTLINE);
        let rect = key_rect(rect, range, *key).shrink(1.0);
        painter.rect_stroke(rect, 0.0, outline, egui::StrokeKind::Inside);
    }
}

fn key_rect(rect: Rect, range: (u8, u8), note: u8) -> Rect {
    let bounds = |note: u8| {
        let whites = (0..note).filter(|&n| !black(n)).count() as f32;
        match black(note) {
            true => (whites - BLACK_HALF, whites + BLACK_HALF),
            false => (whites, whites + 1.0),
        }
    };
    let left = bounds(range.0).0;
    let right = bounds(range.1).1;
    let scale = rect.width() / (right - left);
    let (start, end) = bounds(note);
    let height = match black(note) {
        true => BLACK_HEIGHT,
        false => 1.0,
    };
    Rect::from_min_max(
        egui::pos2(rect.left() + (start - left) * scale, rect.top()),
        egui::pos2(
            rect.left() + (end - left) * scale,
            rect.top() + rect.height() * height,
        ),
    )
}

fn black(note: u8) -> bool {
    matches!(note % 12, 1 | 3 | 6 | 8 | 10)
}
