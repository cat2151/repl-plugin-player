//! The events of a MIDI clip on the timeline, one per UMP, for the event list.
use crate::notes::{integer, notes_at};
use serde_json::Value;

pub struct Event {
    /// Timeline beats.
    pub beat: f64,
    /// Ticks in the clip, from the clip's stored events.
    pub tick: Option<u64>,
    pub words: Vec<u32>,
    /// For a note-on, the beats to its note-off, cut at the clip's end.
    pub length: Option<f64>,
    /// The index in the clip's events, which is the `eventIndex` of the stored event when
    /// `tick` is known.
    pub index: usize,
    /// For a note-on, the index of its note-off in the clip's events.
    pub off: Option<usize>,
}

fn words(event: &Value) -> Option<Vec<u32>> {
    let words = event["words"].as_array()?;
    words
        .iter()
        .map(|word| integer(word).and_then(|w| u32::try_from(w).ok()))
        .collect()
}

/// The ticks of `events` from `midi` (the clip's `getClipUmpEvents`), which lists the
/// same events in the same order; `None` for each when the two lists differ.
fn ticks(events: &[Value], midi: &Value) -> Vec<Option<u64>> {
    let stored = midi["events"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let same = stored.len() == events.len()
        && stored
            .iter()
            .zip(events)
            .all(|(a, b)| words(a).is_some() && words(a) == words(b));
    if !same {
        return vec![None; events.len()];
    }
    stored.iter().map(|event| integer(&event["tick"])).collect()
}

/// The clip's events from `start` to `end` (beats); a note-on at `end` is not heard and
/// is left out, while the note-offs there are kept.
pub(crate) fn project_events(
    events: &Value,
    midi: &Value,
    start: f64,
    end: f64,
    sample_to_beat: impl Fn(u64) -> f64,
) -> Vec<Event> {
    let list = events.as_array().map(Vec::as_slice).unwrap_or_default();
    let mut notes = vec![None; list.len()];
    for note in notes_at(events, "sample") {
        let from = sample_to_beat(note.start);
        let to = note.end.map(&sample_to_beat).unwrap_or(end).min(end);
        notes[note.event] = Some(((to - from).max(0.0), note.off));
    }
    let ticks = ticks(list, midi);
    list.iter()
        .zip(notes)
        .zip(ticks)
        .enumerate()
        .filter_map(|(index, ((event, note), tick))| {
            let beat = sample_to_beat(integer(&event["sample"])?);
            let inside = start <= beat && (beat < end || (beat <= end && note.is_none()));
            inside.then_some(Event {
                beat,
                tick,
                words: words(event)?,
                length: note.map(|(length, _)| length),
                index,
                off: note.and_then(|(_, off)| off),
            })
        })
        .collect()
}
