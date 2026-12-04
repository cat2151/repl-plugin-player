//! What the pane's keys ask the app for, from the cursor and the rows at timeline ticks.
use super::cells;
use super::cursor::{self, Cursor, Move};
use super::meter::{beats, Meter};
use repl_extension_api::clips::{Event, NoteOn, Request};
use std::ops::RangeInclusive;

/// The note-on in `words` as it is to sound, on its own group and channel.
fn sounded(words: &[u32]) -> Option<NoteOn> {
    let (key, velocity) = cells::note_on(words)?;
    let first = words[0];
    Some(NoteOn {
        group: ((first >> 24) & 0xf) as u8,
        channel: ((first >> 16) & 0xf) as u8,
        key,
        velocity,
    })
}

/// A request to hear the note-on under `cursor`, or with `chord` every note-on at its tick
/// (`at`); none when the cursor is not on a note-on. The notes last as long as the longest.
fn audition(cursor: Option<Cursor>, events: &[Event], at: &[i64], chord: bool) -> Option<Request> {
    let Some(Cursor::Row(index)) = cursor else {
        return None;
    };
    let event = events.get(index)?;
    cells::note_on(&event.words)?;
    let rows = events.iter().zip(at);
    let notes: Vec<_> = rows
        .enumerate()
        .filter(|(row, (_, &tick))| *row == index || (chord && tick == at[index]))
        .filter_map(|(_, (event, _))| {
            // A note-on gets its length from the app; one without sounds a beat.
            Some((sounded(&event.words)?, event.length.unwrap_or(1.0)))
        })
        .collect();
    Some(Request::Audition {
        notes: notes.iter().map(|(note, _)| *note).collect(),
        start: event.beat,
        length: notes.iter().map(|(_, length)| *length).fold(0.0, f64::max),
    })
}

/// What landing on `cursor` by `step` asks for, as in cat-smf-editor: a move by rows hears
/// the landing note-on, a move by beats every note-on at its tick, and a move by measures
/// plays the landing measure to its end; none without a cursor.
pub fn landed(
    step: Move,
    cursor: Option<Cursor>,
    events: &[Event],
    at: &[i64],
    meter: &Meter,
) -> Option<Request> {
    let tick = cursor::tick(cursor?, at)?;
    Some(match step {
        Move::Measure(_) => {
            let measure = meter.position(tick).measure;
            Request::Play {
                beat: beats(meter.measure_of(tick)),
                end: Some(beats(meter.measure_start(measure + 1))),
            }
        }
        Move::Beat(_) => hear(cursor, events, at, true),
        _ => hear(cursor, events, at, false),
    })
}

/// [`audition`], or stopping the notes heard when the cursor is on no note-on.
pub fn hear(cursor: Option<Cursor>, events: &[Event], at: &[i64], chord: bool) -> Request {
    audition(cursor, events, at, chord).unwrap_or(Request::Audition {
        notes: vec![],
        start: 0.0,
        length: 0.0,
    })
}

/// Playing from the cursor, whether or not playback plays; from the start without a cursor.
pub fn play(cursor: Option<Cursor>, at: &[i64]) -> Option<Request> {
    let tick = match cursor {
        Some(cursor) => cursor::tick(cursor, at)?,
        None => 0,
    };
    Some(Request::Play {
        beat: beats(tick),
        end: None,
    })
}

/// Repeating from the start of the measure of the first selected row to the end of the
/// measure of the last; without a selection, the cursor's measure.
pub fn repeat(
    selection: Option<RangeInclusive<usize>>,
    cursor: Option<Cursor>,
    at: &[i64],
    meter: &Meter,
) -> Option<Request> {
    let (first, last) = match selection {
        Some(rows) => (*at.get(*rows.start())?, *at.get(*rows.end())?),
        None => {
            let tick = cursor::tick(cursor?, at)?;
            (tick, tick)
        }
    };
    let end = meter.measure_start(meter.position(last).measure + 1);
    Some(Request::Repeat {
        start: beats(meter.measure_of(first)),
        end: beats(end),
    })
}
