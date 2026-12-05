//! Between a pattern and the clips that sound it: reading a clip's events back into a pattern,
//! and ticks as samples.
use crate::{Event, TICKS_PER_BEAT};
use std::collections::{BTreeMap, VecDeque};

/// `ticks` at `bpm` as samples, as UAPMD sounds a clip created at that tempo.
pub fn samples(ticks: u64, bpm: f64, sample_rate: f64) -> u64 {
    (ticks as f64 / TICKS_PER_BEAT as f64 * 60.0 / bpm * sample_rate).round() as u64
}

#[derive(Clone, Copy)]
struct Voice {
    on: bool,
    /// Group, channel and pitch: a Note Off ends the earliest held note with the same key.
    key: (u32, u32, u32),
}

/// MIDI 1.0 (type 2) and 2.0 (type 4) Note On / Note Off; a velocity-zero Note On ends a note.
fn voice(words: &[u32]) -> Option<Voice> {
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
        key: ((word >> 24) & 15, (word >> 16) & 15, (word >> 8) & 127),
    })
}

/// The Note Off of the same UMP type as `on`.
fn note_off(on: &[u32]) -> Vec<u32> {
    let head = on[0] & 0xff0f_ff00 | 8 << 20;
    if on[0] >> 28 == 2 {
        vec![head]
    } else {
        vec![head, 0]
    }
}

/// One sounding note of a pattern, in ticks from its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub pitch: u8,
    pub start: u64,
    pub end: u64,
}

/// The notes of `events` (sorted by tick); a Note Off ends the earliest held note with its key,
/// and a note never ended lasts to `length`.
pub fn notes(events: &[Event], length: u64) -> Vec<Note> {
    let mut out: Vec<Note> = Vec::new();
    let mut held: BTreeMap<(u32, u32, u32), VecDeque<usize>> = BTreeMap::new();
    for event in events {
        let Some(v) = voice(&event.words) else {
            continue;
        };
        if v.on {
            held.entry(v.key).or_default().push_back(out.len());
            out.push(Note {
                pitch: v.key.2 as u8,
                start: event.tick,
                end: length,
            });
        } else if let Some(index) = held.get_mut(&v.key).and_then(VecDeque::pop_front) {
            out[index].end = event.tick;
        }
    }
    out
}

/// A pattern's events from its audition clip's events (sorted by tick). Drops NOOPs (the
/// clip-length marker) and whatever starts at or after `length`; a note still sounding at
/// `length` ends there.
pub fn from_clip(events: &[Event], length: u64) -> Vec<Event> {
    let mut out: Vec<Event> = Vec::new();
    // Index in `out` of each held Note On, or `None` for one dropped past `length`.
    let mut held: BTreeMap<(u32, u32, u32), VecDeque<Option<usize>>> = BTreeMap::new();
    for event in events {
        if event.words.first().is_none_or(|&w| w == 0) {
            continue;
        }
        match voice(&event.words) {
            Some(v) if v.on => {
                let index = (event.tick < length).then(|| {
                    out.push(event.clone());
                    out.len() - 1
                });
                held.entry(v.key).or_default().push_back(index);
            }
            Some(v) => match held.get_mut(&v.key).and_then(VecDeque::pop_front) {
                Some(Some(_)) => out.push(Event {
                    tick: event.tick.min(length),
                    words: event.words.clone(),
                }),
                Some(None) => {}
                None if event.tick < length => out.push(event.clone()),
                None => {}
            },
            None if event.tick < length => out.push(event.clone()),
            None => {}
        }
    }
    for index in held.into_values().flatten().flatten() {
        let words = note_off(&out[index].words);
        out.push(Event {
            tick: length,
            words,
        });
    }
    out.sort_by_key(|e| e.tick);
    out
}
