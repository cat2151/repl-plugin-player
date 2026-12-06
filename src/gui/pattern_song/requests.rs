//! `repl.patternSong.*`, called on the script's thread after `script_ui` found the GUI there.
//! `replace` builds a whole set of patterns and Song placements (ADR 0062) here, so a bad
//! request fails in its cell; the GUI takes both requests at its next frame.
use pattern_song::{Collection, Event};
use serde::Deserialize;
use serde_json::Value;
use std::cell::RefCell;

#[derive(Default)]
struct Requested {
    collection: Option<Collection>,
    play: bool,
}
thread_local! { static REQUESTED: RefCell<Requested> = RefCell::default(); }

pub(crate) fn replace(input: &Value) -> Result<Value, String> {
    let collection = collection(input)?;
    REQUESTED.with_borrow_mut(|requested| requested.collection = Some(collection));
    Ok(Value::Null)
}

pub(crate) fn play() -> Result<Value, String> {
    REQUESTED.with_borrow_mut(|requested| requested.play = true);
    Ok(Value::Null)
}

/// What a run left unread does not reach the next one.
pub(crate) fn clear() {
    REQUESTED.take();
}

pub(super) fn take_collection() -> Option<Collection> {
    REQUESTED.with_borrow_mut(|requested| requested.collection.take())
}

pub(super) fn take_play() -> bool {
    REQUESTED.with_borrow_mut(|requested| std::mem::take(&mut requested.play))
}

/// The call's other fields (`api`) are not read.
#[derive(Deserialize)]
struct Request {
    patterns: Vec<PatternRequest>,
    #[serde(default)]
    placements: Vec<PlacementRequest>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PatternRequest {
    track_id: String,
    #[serde(default)]
    events: Vec<EventRequest>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EventRequest {
    tick: u64,
    words: Vec<u32>,
}

/// `pattern` and `lane` are indexes into the patterns and the lanes; `measure` starts at 1.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlacementRequest {
    pattern: usize,
    #[serde(default)]
    lane: usize,
    measure: u32,
}

fn collection(input: &Value) -> Result<Collection, String> {
    let request = Request::deserialize(input).map_err(|e| format!("patternSong: {e}"))?;
    let mut collection = Collection::default();
    let mut patterns = Vec::new();
    for pattern in request.patterns {
        let id = collection.create_pattern(&pattern.track_id);
        let events: Vec<Event> = (pattern.events.into_iter())
            .map(|e| Event {
                tick: e.tick,
                words: e.words,
            })
            .collect();
        let length = collection.pattern(id).map_or(0, |p| p.length());
        // The same rules as an edit taken back from the audition clip.
        let events = pattern_song::from_clip(&events, length);
        collection
            .set_events(id, events)
            .map_err(|e| e.to_string())?;
        patterns.push(id);
    }
    let lanes = request.placements.iter().map(|p| p.lane + 1).max();
    let lanes: Vec<u64> = (0..lanes.unwrap_or(1))
        .map(|_| collection.add_lane())
        .collect();
    for (index, placement) in request.placements.iter().enumerate() {
        let pattern = (patterns.get(placement.pattern))
            .ok_or(format!("patternSong: placements[{index}] has no pattern"))?;
        collection
            .place(lanes[placement.lane], placement.measure, *pattern)
            .map_err(|e| format!("patternSong: placements[{index}]: {e}"))?;
    }
    Ok(collection)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn places_by_index_on_lanes_made_for_the_highest_index() {
        let on = 0x2090_3c64_u32;
        let collection = collection(&json!({
            "patterns": [{"trackId": "t", "events": [{"tick": 0, "words": [on]}]}],
            "placements": [{"pattern": 0, "measure": 1}, {"pattern": 0, "lane": 1, "measure": 1}]
        }))
        .unwrap();
        // Two lanes for the placements, and the empty one below the last.
        assert_eq!(collection.lanes.len(), 3);
        let rendered = collection.render();
        assert_eq!(rendered.len(), 2);
        // A Note On without its Off is closed at the pattern's end.
        assert_eq!(rendered[0].events.len(), 2);
    }

    #[test]
    fn an_overlap_or_a_missing_pattern_fails() {
        let overlap = json!({"patterns": [{"trackId": "t"}],
            "placements": [{"pattern": 0, "measure": 1}, {"pattern": 0, "measure": 1}]});
        assert!(collection(&overlap).is_err());
        let missing = json!({"patterns": [], "placements": [{"pattern": 0, "measure": 1}]});
        assert!(collection(&missing).is_err());
    }
}
