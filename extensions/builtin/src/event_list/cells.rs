//! The text of each column of an event's row.
use super::meter::{ticks, Meter, Position};
use super::notes::Notes;
use repl_extension_api::clips::Event;

pub const HEADERS: [&str; 8] = [
    "Event", "Delta", "Tick", "MBT", "Raw", "Note", "Duration", "Velocity",
];
/// The columns of [`HEADERS`] shown in Notes mode, in order.
const NOTES: [usize; 4] = [3, 5, 6, 7];
/// The columns of [`HEADERS`] shown in Raw mode, in order.
const RAW: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
pub const MBT: usize = 3;
pub const NOTE: usize = 5;
pub const DURATION: usize = 6;

/// The columns of [`HEADERS`] shown in Raw (`true`) or Notes mode, in order.
pub fn columns(raw: bool) -> &'static [usize] {
    match raw {
        true => &RAW,
        false => &NOTES,
    }
}

/// The characters of the longest text of the columns sized by their content, over every
/// event of the track, as cat-smf-editor measures its time columns.
pub struct Digits {
    pub event: usize,
    pub delta: usize,
    pub tick: usize,
    pub raw: usize,
    measure: usize,
    beat: usize,
    within: usize,
}

impl Digits {
    pub fn new(events: &[Event], meter: &Meter) -> Self {
        let mut digits = Self {
            event: events.len().to_string().len(),
            delta: 1,
            tick: 1,
            raw: 1,
            measure: 1,
            beat: 1,
            within: 1,
        };
        for (index, event) in events.iter().enumerate() {
            let at = ticks(event.beat);
            let position = meter.position(at);
            let delta = at - previous_tick(events, index);
            digits.delta = digits.delta.max(delta.to_string().len());
            digits.tick = digits.tick.max(tick_text(event).len());
            digits.raw = digits.raw.max(raw(&event.words).len());
            digits.measure = digits.measure.max((position.measure + 1).to_string().len());
            digits.beat = digits.beat.max((position.beat + 1).to_string().len());
            digits.within = digits.within.max(position.tick.to_string().len());
        }
        digits
    }

    /// `measure:beat:tick` from 1, each part right-aligned to its longest.
    pub fn mbt(&self, position: Position) -> String {
        format!(
            "{:>measure$}:{:>beat$}:{:>tick$}",
            position.measure + 1,
            position.beat + 1,
            position.tick,
            measure = self.measure,
            beat = self.beat,
            tick = self.within
        )
    }

    /// The position of a row with no event: `measure:beat`, or the measure alone for a
    /// whole measure.
    pub fn rest(&self, position: Position, whole_measure: bool) -> String {
        match whole_measure {
            true => format!("{:>measure$}", position.measure + 1, measure = self.measure),
            false => format!(
                "{:>measure$}:{:>beat$}",
                position.measure + 1,
                position.beat + 1,
                measure = self.measure,
                beat = self.beat
            ),
        }
    }

    /// The characters of [`Digits::mbt`].
    pub fn mbt_chars(&self) -> usize {
        self.measure + self.beat + self.within + 2
    }
}

fn tick_text(event: &Event) -> String {
    event
        .tick
        .map_or_else(|| "-".into(), |tick| tick.to_string())
}

const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// A note-on's key and velocity in 7 bits. A MIDI 2.0 velocity keeps its top 7 bits;
/// a MIDI 1.0 note-on with velocity 0 is a note-off.
pub fn note_on(words: &[u32]) -> Option<(u8, u8)> {
    let first = *words.first()?;
    let key = ((first >> 8) & 0x7f) as u8;
    match (first >> 28, (first >> 20) & 0xf) {
        (2, 9) if first & 0x7f > 0 => Some((key, (first & 0x7f) as u8)),
        (4, 9) => Some((key, (words.get(1)? >> 25) as u8)),
        _ => None,
    }
}

pub fn note_name(key: u8) -> String {
    format!(
        "{}{}",
        NAMES[usize::from(key % 12)],
        i16::from(key) / 12 - 1
    )
}

/// The UMP as bytes, high byte first, as uapmd-app shows it.
pub fn raw(words: &[u32]) -> String {
    let bytes: Vec<_> = words
        .iter()
        .flat_map(|word| word.to_be_bytes())
        .map(|byte| format!("{byte:02X}"))
        .collect();
    bytes.join(" ")
}

/// The words of a UMP by the message type in the top 4 bits of its first word, as the UMP
/// specification sizes them.
const WORDS: [usize; 16] = [1, 1, 1, 2, 2, 4, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4];

/// The UMP `text` writes in hex: words apart (`40903c00 c8000000`) or bytes apart as [`raw`]
/// shows them; none when it is not one whole message.
pub fn parse_raw(text: &str) -> Option<Vec<u32>> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let hex = |token: &str| match token.len() {
        1..=8 => u32::from_str_radix(token, 16).ok(),
        _ => None,
    };
    let bytes = tokens.len().is_multiple_of(4) && tokens.iter().all(|token| token.len() == 2);
    let words: Vec<u32> = match bytes {
        true => (tokens.chunks(4))
            .map(|word| u32::from_str_radix(&word.concat(), 16).ok())
            .collect::<Option<_>>()?,
        false => tokens
            .iter()
            .map(|token| hex(token))
            .collect::<Option<_>>()?,
    };
    let first = *words.first()?;
    (words.len() == WORDS[(first >> 28) as usize]).then_some(words)
}

/// The timeline tick a row's Delta counts from: the previous row's, or 0 for the first.
pub fn previous_tick(events: &[Event], index: usize) -> i64 {
    index
        .checked_sub(1)
        .and_then(|previous| events.get(previous))
        .map_or(0, |event| ticks(event.beat))
}

/// Every column of row `index`, numbers right-aligned to their longest. Delta is in ticks
/// from the previous row. A note-on's Duration is `?` without a length, and its Velocity
/// is left out after the first when every note-on has the same. Without the Raw column
/// (`raw_mode` false), a row that is no note-on shows its message in the Note column.
pub fn row(
    events: &[Event],
    index: usize,
    meter: &Meter,
    digits: &Digits,
    notes: &Notes,
    raw_mode: bool,
) -> [String; 8] {
    let event = &events[index];
    let at = ticks(event.beat);
    let delta = at - previous_tick(events, index);
    let note = note_on(&event.words);
    let velocity = |velocity: u8| match notes.uniform_velocity {
        Some(head) if head != index => String::new(),
        _ => velocity.to_string(),
    };
    [
        format!("{:>width$}", index + 1, width = digits.event),
        format!("{delta:>width$}", width = digits.delta),
        format!("{:>width$}", tick_text(event), width = digits.tick),
        digits.mbt(meter.position(at)),
        raw(&event.words),
        match (note, raw_mode) {
            (Some((key, _)), _) => note_name(key),
            (None, false) => super::describe::text(&event.words),
            (None, true) => String::new(),
        },
        match (note, event.length) {
            (Some(_), Some(length)) => ticks(length).to_string(),
            (Some(_), None) => "?".into(),
            _ => String::new(),
        },
        note.map_or_else(String::new, |(_, value)| velocity(value)),
    ]
}
