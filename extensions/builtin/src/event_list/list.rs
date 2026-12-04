//! The scrolled rows of the list, with the selection and the repeat over them.
use super::cells::{self, Digits, MBT};
use super::cursor::Cursor;
use super::describe;
use super::draw::{self, RowStyle};
use super::layout::{self, Layout};
use super::meter::Meter;
use super::notes::Notes;
use super::rows::{Rows, Shown};
use eframe::egui::{self, Rect};
use repl_extension_api::clips::Event;
use std::ops::RangeInclusive;

/// What the rows are drawn from.
pub struct List<'a> {
    pub events: &'a [Event],
    pub rows: &'a Rows,
    pub meter: &'a Meter,
    pub digits: &'a Digits,
    pub notes: &'a Notes,
    pub layout: &'a Layout,
    pub cursor: Option<Cursor>,
    /// The events selected, by index.
    pub selection: Option<RangeInclusive<usize>>,
    /// The shown row the playhead is in.
    pub playing: Option<usize>,
    /// The repeat in timeline ticks.
    pub repeat: Option<(i64, i64)>,
}

/// Draws the rows, with the shown row `center` in the middle of the viewport; `each` is
/// called with every event row drawn and its rect. Returns the shown row clicked.
pub fn show(
    ui: &mut egui::Ui,
    list: &List,
    center: Option<usize>,
    each: &mut dyn FnMut(&mut egui::Ui, usize, Rect),
) -> Option<usize> {
    let layout = list.layout;
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("event-list")
        .auto_shrink([false, false]);
    if let Some(row) = center {
        // As cat-smf-editor keeps the cursor and the playing row on the vertical center.
        let viewport = ui.available_height().max(layout.height);
        let offset = ((row as f32 + 0.5) * layout.stride - viewport * 0.5).max(0.0);
        scroll = scroll.vertical_scroll_offset(offset);
    }
    let count = list.rows.shown.len();
    let mut clicked = None;
    scroll.show_rows(ui, layout.height, count, |ui, range| {
        let top = ui.max_rect().top() - range.start as f32 * layout.stride;
        let x = ui.max_rect().x_range();
        let y = |row: usize| top + row as f32 * layout.stride;
        for row in range.clone() {
            let (cells, style) = row_of(list, row);
            let response = draw::draw_row(ui, &cells, layout, &style, egui::Sense::click());
            if response.clicked() {
                clicked = Some(row);
            }
            if let Shown::Event(index) = list.rows.shown[row] {
                each(ui, index, response.rect);
            }
        }
        if let Some((first, last)) = selected_rows(list) {
            draw::selection(ui, x, y(first), y(last + 1));
        }
        if let (Some((a, b)), false) = (list.repeat, list.rows.at.is_empty()) {
            let sounding = |tick: i64| {
                let row = list.rows.at.partition_point(|&at| at <= tick);
                y(row.saturating_sub(1))
            };
            draw::repeat(ui, x, sounding(a), sounding(b));
        }
        if let Some(Cursor::Gap(tick)) = list.cursor {
            if list.rows.row_of(Cursor::Gap(tick)).is_none() {
                draw::gap_mark(ui, x, y(gap_row(&list.rows.at, tick)));
            }
        }
    });
    clicked
}

/// The first and last shown row of the selected events.
fn selected_rows(list: &List) -> Option<(usize, usize)> {
    let selection = list.selection.as_ref()?;
    let inside = |shown: &Shown| matches!(shown, Shown::Event(index) if selection.contains(index));
    let first = list.rows.shown.iter().position(inside)?;
    let last = list.rows.shown.iter().rposition(inside)?;
    Some((first, last))
}

/// The texts and style of shown row `row`.
fn row_of(list: &List, row: usize) -> ([String; 8], RowStyle) {
    let rows = list.rows;
    let tick = rows.at[row];
    let position = list.meter.position(tick);
    let color = layout::beat_color(position.beat);
    let playing = list.playing == Some(row);
    let index = match rows.shown[row] {
        Shown::Event(index) => index,
        Shown::Beat { measure } => {
            let mut cells: [String; 8] = Default::default();
            cells[MBT] = list.digits.rest(position, measure);
            let style = RowStyle {
                selected: list.cursor == Some(Cursor::Gap(tick)),
                playing,
                boundary: Some(layout::rest_boundary(position.beat)),
                beat: Some(color),
                wide: true,
                ..Default::default()
            };
            return (cells, style);
        }
    };
    let raw = list.layout.raw;
    let event = &list.events[index];
    let mut cells = cells::row(list.events, index, list.meter, list.digits, list.notes, raw);
    if let Some(fold) = rows.fold(index) {
        cells[cells::NOTE] = describe::folded(fold.iter().map(|&index| &list.events[index]));
    }
    let previous = row.checked_sub(1).map(|previous| rows.at[previous]);
    let boundary = layout::boundary(list.meter, tick, previous);
    // The first row at this tick starts its beat.
    let first = rows.at[..row]
        .iter()
        .rposition(|&at| at != tick)
        .map_or(0, |at| at + 1);
    let beat_head = first.checked_sub(1).is_none_or(|before| {
        let before = list.meter.position(rows.at[before]);
        (before.measure, before.beat) != (position.measure, position.beat)
    });
    let note = cells::note_on(&event.words).is_some();
    let keys = match raw {
        true => vec![],
        false => keys(list, row),
    };
    let style = RowStyle {
        selected: list.cursor == Some(Cursor::Row(index)),
        playing,
        boundary,
        beat: draw::beat_number(color, boundary.is_some(), beat_head),
        wide: !raw && !note && keys.is_empty(),
        note,
        caution: list.notes.overlaps[index],
        range: list.notes.range,
        keys,
    };
    (cells, style)
}

/// Notes mode: on the last event row at its tick, the keys of every note-on at the tick,
/// each with whether the cursor is on it.
fn keys(list: &List, row: usize) -> Vec<(u8, bool)> {
    let rows = list.rows;
    let tick = rows.at[row];
    if rows.at.get(row + 1) == Some(&tick) {
        return vec![];
    }
    let first = rows.at[..row]
        .iter()
        .rposition(|&at| at != tick)
        .map_or(0, |at| at + 1);
    (rows.shown[first..=row].iter())
        .filter_map(|shown| match shown {
            Shown::Event(index) => {
                let (key, _) = cells::note_on(&list.events[*index].words)?;
                Some((key, list.cursor == Some(Cursor::Row(*index))))
            }
            Shown::Beat { .. } => None,
        })
        .collect()
}

/// The row a gap at `tick` is drawn above.
pub fn gap_row(at: &[i64], tick: i64) -> usize {
    at.partition_point(|&row| row < tick)
}
