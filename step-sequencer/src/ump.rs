//! Notes paired from the clip's UMP events, and what each step of a pitch shows.
use crate::time::{Grid, Measure};
use std::collections::{HashMap, VecDeque};

/// One clip event as `getClipUmpEvents` returns it. Events other than Note On / Note Off
/// (NOOP, Flex Data, CC…) are read past and never edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub tick: u64,
    pub words: Vec<u32>,
}

/// The velocity of placed notes: MIDI 1.0 velocity 100 as a MIDI 2.0 16-bit velocity.
pub const VELOCITY: u16 = 100 << 9;

/// One sounding note with a paired Note Off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub pitch: u8,
    pub group: u8,
    pub channel: u8,
    pub start: u64,
    pub end: u64,
    /// Indices of the Note On / Note Off in the events.
    pub on: usize,
    pub off: usize,
}

impl Note {
    /// Zero-length notes still occupy the step they start in.
    pub fn covers(&self, start: u64, end: u64) -> bool {
        self.start < end && self.end.max(self.start + 1) > start
    }
}

/// What one step of one pitch shows. `aligned` is false for notes whose start or end is off
/// the step grid (MML or recorded input).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Empty,
    Head { aligned: bool },
    Continuation { aligned: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Voice {
    pub on: bool,
    pub group: u8,
    pub channel: u8,
    pub pitch: u8,
}

/// MIDI 1.0 (type 2) and 2.0 (type 4) Note On / Note Off; a velocity-zero Note On ends a note.
pub(crate) fn voice(words: &[u32]) -> Option<Voice> {
    let word = *words.first()?;
    let kind = word >> 28;
    let status = (word >> 20) & 15;
    if (kind != 2 && kind != 4) || (status != 8 && status != 9) {
        return None;
    }
    let velocity = if kind == 2 {
        word & 127
    } else {
        words.get(1)? >> 16
    };
    Some(Voice {
        on: status == 9 && velocity > 0,
        group: ((word >> 24) & 15) as u8,
        channel: ((word >> 16) & 15) as u8,
        pitch: ((word >> 8) & 127) as u8,
    })
}

/// A MIDI 2.0 Note On (velocity [`VELOCITY`]) or Note Off.
pub(crate) fn words(on: bool, group: u8, channel: u8, pitch: u8) -> Vec<u32> {
    let status: u32 = if on { 9 } else { 8 };
    vec![
        0x4000_0000
            | u32::from(group & 15) << 24
            | status << 20
            | u32::from(channel & 15) << 16
            | u32::from(pitch & 127) << 8,
        if on { u32::from(VELOCITY) << 16 } else { 0 },
    ]
}

/// Paired notes, ordered by pitch then start. A Note Off ends the earliest held note of the
/// same group, channel and pitch, as the timeline projection pairs them.
pub fn notes(events: &[Event]) -> Vec<Note> {
    let mut notes: Vec<Note> = Vec::new();
    let mut held: HashMap<(u8, u8, u8), VecDeque<usize>> = HashMap::new();
    let mut open = Vec::new();
    for (index, event) in events.iter().enumerate() {
        let Some(v) = voice(&event.words) else {
            continue;
        };
        let key = (v.group, v.channel, v.pitch);
        if v.on {
            held.entry(key).or_default().push_back(open.len());
            open.push((index, event.tick, None));
        } else if let Some(queue) = held.get_mut(&key) {
            if let Some(&first) = queue.front().filter(|&&i| open[i].1 <= event.tick) {
                open[first].2 = Some((index, event.tick));
                queue.pop_front();
            }
        }
    }
    for (on, start, off) in open {
        let Some((off, end)) = off else {
            continue;
        };
        let v = voice(&events[on].words).unwrap();
        notes.push(Note {
            pitch: v.pitch,
            group: v.group,
            channel: v.channel,
            start,
            end,
            on,
            off,
        });
    }
    notes.sort_by_key(|n| (n.pitch, n.start, n.on));
    notes
}

/// The cells of `pitch` across `measure`. A head wins over a continuation in the same step.
pub fn cells(grid: &Grid, notes: &[Note], measure: &Measure, pitch: u8) -> Vec<Cell> {
    let notes: Vec<_> = notes.iter().filter(|n| n.pitch == pitch).collect();
    let aligned = |n: &Note| grid.on_grid(n.start) && grid.on_grid(n.end.max(n.start + 1));
    (0..measure.len())
        .map(|step| {
            let (start, end) = measure.bounds(step);
            if let Some(n) = notes.iter().find(|n| (start..end).contains(&n.start)) {
                Cell::Head {
                    aligned: aligned(n),
                }
            } else if let Some(n) = notes.iter().find(|n| n.covers(start, end)) {
                Cell::Continuation {
                    aligned: aligned(n),
                }
            } else {
                Cell::Empty
            }
        })
        .collect()
}
