//! The selected track's events in timeline order: in Notes mode one row per note and per
//! other event, in Raw mode one UMP per row.
mod cell_edit;
mod cells;
mod cursor;
mod describe;
mod draw;
mod edits;
mod field;
mod keys;
mod layout;
mod list;
mod meter;
mod notes;
mod probe;
mod requests;
mod rows;

use cell_edit::{Column, Value};
use cells::{Digits, HEADERS};
use cursor::Cursor;
use draw::RowStyle;
use edits::Edit;
use eframe::egui;
use field::{Field, Outcome};
use keys::Action;
use layout::{cell_rect, Layout, ROW_SPACING};
use list::List;
use meter::{beats, ticks, Meter};
use notes::Notes;
use repl_extension_api::{
    clips::{Change, Event, Request},
    Frame,
};
use rows::Rows;

pub fn show(ui: &mut egui::Ui, frame: &Frame) {
    let Some(clips) = &frame.clips else {
        return;
    };
    let events = match clips.selected.get() {
        Some(_) => clips.events,
        None => &[],
    };
    let meter = Meter::new(clips.signatures);
    let at: Vec<i64> = events.iter().map(|event| ticks(event.beat)).collect();
    // Per pane instance: the app draws each instance under its own id.
    let raw_id = ui.scope_id().with("event-list-raw");
    let mut raw = ui
        .data(|data| data.get_temp::<bool>(raw_id))
        .unwrap_or(false);
    let mut rows = Rows::new(events, &at, raw, &meter);
    let state = ui.scope_id().with("event-list-cursor");
    let focus = clips.focus;
    let switched_id = ui.scope_id().with("event-list-switched");
    let anchor_id = ui.scope_id().with("event-list-anchor");
    let mut anchor = ui
        .data(|data| data.get_temp::<Option<usize>>(anchor_id))
        .flatten();
    let stored = ui
        .data(|data| data.get_temp::<Option<Cursor>>(state))
        .flatten();
    let mut cursor = (stored.and_then(|cursor| rows.to_shown(cursor)))
        .and_then(|cursor| resolve(cursor, &rows.at))
        .map(|cursor| rows.to_event(cursor));
    // The app's beat replaces the kept cursor before this frame's keys move it.
    let shown_by_app = clips.reveal.and_then(|beat| {
        let first = resolve(Cursor::Gap(ticks(beat)), &rows.at)?;
        Some(rows.to_event(first))
    });
    if shown_by_app.is_some() {
        cursor = shown_by_app;
    }
    let field_id = ui.scope_id().with("event-list-field");
    let text_id = ui.scope_id().with("event-list-field-text");
    let last_id = ui.scope_id().with("event-list-last-value");
    let mut field = ui
        .data(|data| data.get_temp::<Option<Field>>(field_id))
        .flatten();
    let mut last = ui
        .data(|data| data.get_temp::<Option<(Column, Value)>>(last_id))
        .flatten();
    let mut moved = false;
    let mut opened = false;
    let mut switched = false;
    let mut toggled = false;
    let push = |request| {
        let mut requests = clips.requests.take();
        requests.push(request);
        clips.requests.set(requests);
    };
    // Moving the cursor stops playback first, as cat-smf-editor does.
    let mut transport = clips.playing;
    let mut stop_playing = || {
        if std::mem::take(&mut transport) {
            push(Request::Stop);
        }
    };
    for action in keys::actions(ui, focus, clips.keys) {
        let mut edited = false;
        let row = match cursor {
            Some(Cursor::Row(row)) => Some(row),
            _ => None,
        };
        let request = match action {
            Action::Cursor(step) => {
                let shown = cursor.and_then(|cursor| rows.to_shown(cursor));
                cursor = cursor::apply(shown, step, &rows.at, &meter)
                    .map(|cursor| rows.to_event(cursor));
                moved = true;
                if cursor.is_some() {
                    stop_playing();
                }
                requests::landed(step, cursor, events, &at, &meter)
            }
            Action::Mode => {
                // The cursor stays on its event, or on the row before a hidden one.
                raw = !raw;
                rows = Rows::new(events, &at, raw, &meter);
                cursor = cursor.and_then(|cursor| rows.snap(cursor));
                toggled = true;
                None
            }
            Action::Play => requests::play(cursor, &at),
            Action::Stop => {
                push(Request::Stop);
                Some(Request::ClearRepeat)
            }
            Action::Anchor => {
                anchor = match (anchor, cursor) {
                    (None, Some(Cursor::Row(index))) => Some(index),
                    _ => None,
                };
                None
            }
            Action::ClearSelection => {
                anchor = None;
                None
            }
            Action::Repeat => {
                let selection = cursor::selection(anchor, cursor, &at);
                requests::repeat(selection, cursor, &at, &meter)
            }
            Action::ClearRepeat => Some(Request::ClearRepeat),
            Action::Edit(edit) => {
                // A folded row stands for every event folded into it.
                let selection = cursor::selection(anchor, cursor, &at).map(|s| rows.chosen(s));
                let selection = match edit {
                    Edit::Delete => selection
                        .or_else(|| row.and_then(|row| rows.fold(row)).map(<[usize]>::to_vec)),
                    _ => selection,
                };
                let tick = cursor.and_then(|cursor| match cursor {
                    Cursor::Row(index) => at.get(index).copied(),
                    Cursor::Gap(tick) => Some(tick),
                });
                let request = edits::request(edit, selection, row, tick, events, &meter);
                edited = request.is_some();
                request
            }
            Action::Cell(column) => {
                let shown = cells::columns(raw).contains(&column.index());
                let row = row.filter(|&row| shown && cell_edit::editable(column, row, events));
                if let Some(row) = row {
                    // The field takes the keys that follow.
                    field = Some(Field::new(column, row));
                    opened = true;
                    break;
                }
                None
            }
            Action::Again => {
                let again = last.as_ref().zip(row);
                let changes = again.and_then(|((_, value), row)| typed(value, row, &rows, events));
                edited = changes.is_some();
                changes.map(Request::Edit)
            }
            Action::Undo => {
                edited = true;
                Some(Request::Undo)
            }
            Action::Track(forward) => {
                if switch_track(clips.selected, clips.tracks.len(), forward) {
                    // The rows of the other track come next frame; later keys wait for them.
                    switched = true;
                    anchor = None;
                    break;
                }
                None
            }
        };
        if let Some(request) = request {
            push(request);
        }
        if edited {
            // Rows change once the app has edited; later keys wait for the new rows.
            anchor = None;
            break;
        }
    }
    let selection = cursor::selection(anchor, cursor, &at);
    let revealed = ui.data_mut(|data| data.remove_temp::<bool>(switched_id));
    let reveal = moved || opened || toggled || shown_by_app.is_some() || revealed.unwrap_or(false);
    let playing = match clips.playing {
        true => playing_row(&rows.at, ticks(clips.playhead)),
        false => None,
    };
    let digits = Digits::new(events, &meter);
    let notes = Notes::new(events);
    let layout = Layout::new(ui, &digits, raw);
    // Moving the cursor while playing stops following the playhead until playback is seen
    // stopped, so the list stays on the cursor while the stop reaches the transport.
    let follow = ui.scope_id().with("event-list-follow");
    let following =
        clips.playing && !moved && ui.data(|data| data.get_temp(follow)).unwrap_or(true);
    ui.data_mut(|data| data.insert_temp(follow, following || !clips.playing));
    ui.spacing_mut().item_spacing.y = ROW_SPACING;
    let header = HEADERS.map(String::from);
    let plain = RowStyle::default();
    draw::draw_row(ui, &header, &layout, &plain, egui::Sense::hover());
    // A click on the blank area below the rows gives the pane focus, as one on a row does.
    let background = ui.interact(
        ui.available_rect_before_wrap(),
        focus,
        egui::Sense::click() | egui::Sense::FOCUSABLE,
    );
    if background.clicked() {
        ui.memory_mut(|memory| memory.request_focus(focus));
    }
    let center = match (reveal, following) {
        (true, _) => cursor.and_then(|cursor| {
            let gap = |tick| list::gap_row(&rows.at, tick);
            rows.row_of(cursor)
                .or_else(|| cursor::tick(cursor, &at).map(gap))
        }),
        (false, true) => playing,
        (false, false) => None,
    };
    let repeat = clips.repeat.map(|(a, b)| (ticks(a), ticks(b)));
    let list = List {
        events,
        rows: &rows,
        meter: &meter,
        digits: &digits,
        notes: &notes,
        layout: &layout,
        cursor,
        selection,
        playing,
        repeat,
    };
    let mut outcome = None;
    let mut each = |ui: &mut egui::Ui, index: usize, rect: egui::Rect| {
        if let Some(field) = field.as_mut().filter(|field| field.row == index) {
            if let Some(rect) = cell_rect(rect, &layout, field.column) {
                let font = layout.monospace.clone();
                outcome = Some(field.show(ui, rect, text_id, font, &meter));
            }
        }
    };
    let clicked = list::show(ui, &list, center, &mut each);
    if let Some(row) = clicked {
        cursor = Some(rows.to_event(Cursor::Row(row)));
        stop_playing();
        push(requests::hear(cursor, events, &at, true));
        ui.memory_mut(|memory| memory.request_focus(focus));
    }
    let done = match outcome {
        Some(Outcome::Typing) => None,
        Some(Outcome::Done(value)) => Some(value),
        // A field scrolled out of sight is dropped.
        None => field.as_ref().filter(|field| field.shown()).map(|_| None),
    };
    if let Some(value) = done {
        let column_row = field.take().map(|field| (field.column, field.row));
        ui.memory_mut(|memory| memory.request_focus(focus));
        if let (Some(value), Some((column, row))) = (value, column_row) {
            let changes = typed(&value, row, &rows, events);
            last = Some((column, value));
            if let Some(changes) = changes {
                let mut requests = clips.requests.take();
                requests.push(Request::Edit(changes));
                clips.requests.set(requests);
            }
        }
    }
    let kept = match (switched, events.is_empty()) {
        // The other track's cursor is at the same timeline position, as in cat-smf-editor.
        (true, _) => {
            ui.data_mut(|data| data.insert_temp(switched_id, true));
            cursor.or(stored).and_then(|cursor| position(cursor, &at))
        }
        // A track with no rows keeps the position for the next track.
        (false, true) => stored,
        (false, false) => cursor,
    };
    ui.data_mut(|data| {
        data.insert_temp(state, kept);
        data.insert_temp(raw_id, raw);
        data.insert_temp(anchor_id, anchor);
        data.insert_temp(field_id, field);
        data.insert_temp(last_id, last);
    });
}

/// The changes `value` typed into `row` makes; a new position moves every event folded into
/// the row as far.
fn typed(value: &Value, row: usize, rows: &Rows, events: &[Event]) -> Option<Vec<Change>> {
    let mut changes = cell_edit::changes(value, row, events)?;
    if let (&Value::Tick(tick), Some(fold)) = (value, rows.fold(row)) {
        let moved = beats(tick) - events[row].beat;
        changes.extend(fold[1..].iter().map(|&index| Change::Set {
            row: index,
            beat: events[index].beat + moved,
            words: events[index].words.clone(),
        }));
    }
    Some(changes)
}

/// Selects the next or previous of `count` tracks, from the last on to the first and back;
/// with none selected, the first. Whether the selection changed.
fn switch_track(selected: &std::cell::Cell<Option<usize>>, count: usize, forward: bool) -> bool {
    let current = selected.get();
    let next = match current {
        _ if count == 0 => None,
        None => Some(0),
        Some(index) if forward => Some((index + 1) % count),
        Some(index) => Some((index + count - 1) % count),
    };
    let changed = next.is_some() && next != current;
    if changed {
        selected.set(next);
    }
    changed
}

/// The cursor kept from an earlier frame, inside the rows at `at`: a gap on a row's tick is
/// that row.
fn resolve(cursor: Cursor, at: &[i64]) -> Option<Cursor> {
    let last = at.len().checked_sub(1)?;
    Some(match cursor {
        Cursor::Row(index) => Cursor::Row(index.min(last)),
        Cursor::Gap(tick) => {
            let index = at.partition_point(|&row| row < tick);
            match at.get(index) == Some(&tick) {
                true => Cursor::Row(index),
                false => Cursor::Gap(tick),
            }
        }
    })
}

/// The cursor's timeline position, kept as a gap until the rows there are known.
fn position(cursor: Cursor, at: &[i64]) -> Option<Cursor> {
    match cursor {
        Cursor::Row(index) => at.get(index).map(|&tick| Cursor::Gap(tick)),
        gap => Some(gap),
    }
}

/// The last row at or before the playhead's `tick`.
fn playing_row(at: &[i64], tick: i64) -> Option<usize> {
    at.partition_point(|&row| row <= tick).checked_sub(1)
}
