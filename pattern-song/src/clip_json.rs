//! A clip's events as the timeline's JSON gives them and as a script writes them.
use crate::{Event, MEASURE_TICKS};
use serde_json::{json, Value};

/// A clip's `midi` (`getClipUmpEvents`) as events; the JS runtime may give a word as `1.0`.
pub fn clip_events(midi: &Value) -> Vec<Event> {
    let events = midi["events"].as_array().into_iter().flatten();
    let number = |value: &Value| value.as_f64().map(|n| n as u64);
    events
        .filter_map(|event| {
            let words = event["words"].as_array()?;
            Some(Event {
                tick: number(&event["tick"])?,
                words: words
                    .iter()
                    .map(|w| number(w).unwrap_or(0) as u32)
                    .collect(),
            })
        })
        .collect()
}

/// `events` as a clip's events, ended by the NOOP at `length` that keeps the clip a pattern
/// long when an editor's write shrinks it to its last event.
pub fn clip_json(events: &[Event], length: u64) -> Vec<Value> {
    (events.iter())
        .map(|e| json!({"tick": e.tick, "words": e.words}))
        .chain([json!({"tick": length, "words": [0]})])
        .collect()
}

/// A new pattern's C4 on its first step, as the step sequencer places it.
pub fn first_note() -> Vec<Event> {
    let pitch = u32::from(step_sequencer::MIDDLE_C) << 8;
    let step = MEASURE_TICKS / 16;
    vec![
        Event {
            tick: 0,
            words: vec![
                0x4090_0000 | pitch,
                u32::from(step_sequencer::VELOCITY) << 16,
            ],
        },
        Event {
            tick: step,
            words: vec![0x4080_0000 | pitch, 0],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_events_read_words_written_as_floats() {
        let midi = json!({"tickResolution": 480, "events": [
            {"eventIndex": 0, "tick": 0, "words": [1083194368.0, 3355443200u32]},
            {"eventIndex": 1, "tick": 1920.0, "words": [0]}]});
        assert_eq!(
            clip_events(&midi),
            [
                Event {
                    tick: 0,
                    words: vec![0x4090_3c00, 0xc800_0000]
                },
                Event {
                    tick: 1920,
                    words: vec![0]
                }
            ]
        );
    }
}
