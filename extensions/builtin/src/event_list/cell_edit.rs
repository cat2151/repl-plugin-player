//! A value typed into one cell of a row: Pitch, Velocity, Duration, MBT, Raw or Delta, and the
//! changes it makes. A note-on's note-off follows its pitch, its duration and its MBT move;
//! Raw and Delta change the row alone.
use super::{
    cells,
    meter::{beats, ticks, Meter, Position},
};
use repl_extension_api::clips::{Change, Event};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Pitch,
    Velocity,
    Duration,
    Mbt,
    Raw,
    Delta,
}

impl Column {
    /// The column's index in [`cells::HEADERS`].
    pub fn index(self) -> usize {
        match self {
            Column::Delta => 1,
            Column::Mbt => 3,
            Column::Raw => 4,
            Column::Pitch => 5,
            Column::Duration => 6,
            Column::Velocity => 7,
        }
    }
}

/// A value read from a cell's text. Durations, positions and deltas are timeline ticks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Pitch(u8),
    Velocity(u8),
    Duration(i64),
    Tick(i64),
    Words(Vec<u32>),
    /// Ticks after the previous row.
    Delta(i64),
}

/// The value of `text` typed into `column`; none when it does not read as one.
pub fn parse(column: Column, text: &str, meter: &Meter) -> Option<Value> {
    let text = text.trim();
    match column {
        Column::Pitch => pitch(text).map(Value::Pitch),
        Column::Velocity => {
            let velocity = text.parse::<u8>().ok()?;
            (1..=127)
                .contains(&velocity)
                .then_some(Value::Velocity(velocity))
        }
        Column::Duration => {
            let duration = text.parse::<i64>().ok()?;
            (duration > 0).then_some(Value::Duration(duration))
        }
        Column::Mbt => {
            let mut parts = text.split(':').map(|part| part.parse::<i64>().ok());
            let (Some(Some(measure)), Some(Some(beat)), Some(Some(tick)), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                return None;
            };
            let wanted = Position {
                measure: measure - 1,
                beat: beat - 1,
                tick,
            };
            if wanted.measure < 0 || wanted.beat < 0 || tick < 0 {
                return None;
            }
            let start = meter.measure_start(wanted.measure);
            let at = start + wanted.beat * meter.beat_length(start) + tick;
            // A beat or tick past the end of its measure or beat reads as nothing.
            (meter.position(at) == wanted).then_some(Value::Tick(at))
        }
        Column::Raw => cells::parse_raw(text).map(Value::Words),
        Column::Delta => text
            .parse::<u32>()
            .ok()
            .map(|delta| Value::Delta(delta.into())),
    }
}

/// A key as a number, or a name such as `C4`, `F#3` or `Bb2` (C4 is 60).
fn pitch(text: &str) -> Option<u8> {
    if let Ok(key) = text.parse::<u8>() {
        return (key < 128).then_some(key);
    }
    let mut chars = text.chars();
    let class = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (shift, octave) = match rest.chars().next() {
        Some('#') => (1, &rest[1..]),
        Some('b') => (-1, &rest[1..]),
        _ => (0, rest),
    };
    let key = (octave.parse::<i32>().ok()? + 1) * 12 + class + shift;
    u8::try_from(key).ok().filter(|key| *key < 128)
}

/// Whether `column` of `row` can be typed into: Pitch, Velocity and Duration need a note-on,
/// Duration also its note-off.
pub fn editable(column: Column, row: usize, events: &[Event]) -> bool {
    let Some(event) = events.get(row) else {
        return false;
    };
    let note = cells::note_on(&event.words).is_some();
    match column {
        Column::Pitch | Column::Velocity => note,
        Column::Duration => note && off(event, events).is_some(),
        Column::Mbt | Column::Raw | Column::Delta => true,
    }
}

/// The changes `value` makes to `row`; none when it changes nothing or does not apply.
pub fn changes(value: &Value, row: usize, events: &[Event]) -> Option<Vec<Change>> {
    let event = events.get(row)?;
    let set = |row: usize, beat: f64, words: Vec<u32>| Change::Set { row, beat, words };
    let note = cells::note_on(&event.words);
    let changes = match value {
        &Value::Pitch(key) => {
            note?;
            let mut changes = vec![set(row, event.beat, with_key(&event.words, key))];
            if let Some((index, off)) = off(event, events) {
                changes.push(set(index, off.beat, with_key(&off.words, key)));
            }
            changes
        }
        &Value::Velocity(velocity) => {
            note?;
            vec![set(row, event.beat, with_velocity(&event.words, velocity)?)]
        }
        &Value::Duration(duration) => {
            note?;
            let (index, off) = off(event, events)?;
            let beat = event.beat + beats(duration);
            (ticks(beat) != ticks(off.beat)).then_some(())?;
            vec![set(index, beat, off.words.clone())]
        }
        &Value::Tick(tick) => {
            let moved = beats(tick) - event.beat;
            (tick != ticks(event.beat)).then_some(())?;
            let mut changes = vec![set(row, event.beat + moved, event.words.clone())];
            if let Some((index, off)) = note.and_then(|_| off(event, events)) {
                changes.push(set(index, off.beat + moved, off.words.clone()));
            }
            changes
        }
        Value::Words(words) => vec![set(row, event.beat, words.clone())],
        &Value::Delta(delta) => {
            let tick = cells::previous_tick(events, row) + delta;
            vec![set(row, beats(tick), event.words.clone())]
        }
    };
    let same = |change: &Change| match change {
        Change::Set { row, beat, words } => {
            let event = &events[*row];
            ticks(*beat) == ticks(event.beat) && *words == event.words
        }
        _ => false,
    };
    (!changes.iter().all(same)).then_some(changes)
}

/// A note-on's note-off and its row.
fn off<'a>(event: &Event, events: &'a [Event]) -> Option<(usize, &'a Event)> {
    let index = event.off?;
    Some((index, events.get(index)?))
}

/// `words` of a note-on or note-off with the key `key`.
fn with_key(words: &[u32], key: u8) -> Vec<u32> {
    let mut words = words.to_vec();
    if let Some(first) = words.first_mut() {
        *first = (*first & !0x7f00) | u32::from(key) << 8;
    }
    words
}

/// `words` of a note-on with `velocity` (7 bits); a MIDI 2.0 note-on takes it as the top 7 of
/// its 16 bits.
fn with_velocity(words: &[u32], velocity: u8) -> Option<Vec<u32>> {
    let mut words = words.to_vec();
    let velocity = u32::from(velocity);
    match words.first()? >> 28 {
        2 => words[0] = (words[0] & !0x7f) | velocity,
        4 => {
            let second = words.get_mut(1)?;
            *second = (*second & 0xffff) | velocity << 25;
        }
        _ => return None,
    }
    Some(words)
}
