//! A whole set of patterns, Song placements and Scenes as `repl.patternSong.replace` sends it.
use crate::{Collection, Event};
use serde::Deserialize;
use serde_json::Value;

/// The call's other fields (`api`) are not read.
#[derive(Deserialize)]
struct Request {
    patterns: Vec<PatternRequest>,
    #[serde(default)]
    placements: Vec<PlacementRequest>,
    #[serde(default)]
    scenes: Vec<SceneRequest>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneRequest {
    name: String,
    /// Its length in 4/4 measures.
    measures: u32,
    #[serde(default)]
    cells: Vec<CellRequest>,
}

/// `pattern` is an index into the patterns, `lane` one into the Scene's lanes; `measure`
/// starts at 0.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CellRequest {
    pattern: usize,
    #[serde(default)]
    lane: usize,
    measure: u32,
    /// Commented out.
    #[serde(default)]
    disabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PatternRequest {
    track_id: String,
    /// `Pattern {id}` when absent.
    #[serde(default)]
    name: Option<String>,
    /// Its length in 4/4 measures.
    #[serde(default = "one")]
    measures: u32,
    #[serde(default)]
    events: Vec<EventRequest>,
}

fn one() -> u32 {
    1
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
    /// Commented out.
    #[serde(default)]
    disabled: bool,
}

/// The patterns and placements `input` asks for; a bad request fails whole.
pub fn collection(input: &Value) -> Result<Collection, String> {
    let request = Request::deserialize(input).map_err(|e| format!("patternSong: {e}"))?;
    let mut collection = Collection::default();
    let mut patterns = Vec::new();
    for pattern in request.patterns {
        let id = collection.create_pattern(&pattern.track_id);
        if pattern.measures == 0 {
            return Err(format!("patternSong: pattern {id} has no measure"));
        }
        if let Some(p) = collection.patterns.iter_mut().find(|p| p.id == id) {
            p.name = pattern.name.unwrap_or_else(|| p.name.clone());
            p.meters = vec![crate::Meter::FOUR_FOUR; pattern.measures as usize];
        }
        let events: Vec<Event> = (pattern.events.into_iter())
            .map(|e| Event {
                tick: e.tick,
                words: e.words,
            })
            .collect();
        let length = collection.pattern(id).map_or(0, |p| p.length());
        // The same rules as an edit taken back from the audition clip.
        let events = crate::from_clip(&events, length);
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
        let error = |e| format!("patternSong: placements[{index}]: {e}");
        let id = (collection.place(lanes[placement.lane], placement.measure, *pattern))
            .map_err(error)?;
        if placement.disabled {
            collection.toggle_comment(id).map_err(error)?;
        }
    }
    for (index, scene) in request.scenes.iter().enumerate() {
        let cells = (scene.cells.iter().enumerate())
            .map(|(i, cell)| {
                let pattern = (patterns.get(cell.pattern)).ok_or(format!(
                    "patternSong: scenes[{index}].cells[{i}] has no pattern"
                ))?;
                Ok(crate::SceneCell {
                    id: 0,
                    lane: cell.lane,
                    measure: cell.measure,
                    pattern: *pattern,
                    disabled: cell.disabled,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        (collection.add_scene(&scene.name, scene.measures, cells))
            .map_err(|e| format!("patternSong: scenes[{index}]: {e}"))?;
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
    fn a_name_measures_and_a_commented_out_placement_are_taken() {
        let collection = collection(&json!({
            "patterns": [{"trackId": "t", "name": "Verse", "measures": 2}],
            "placements": [{"pattern": 0, "measure": 1}, {"pattern": 0, "measure": 3,
                "disabled": true}]
        }))
        .unwrap();
        let p = &collection.patterns[0];
        assert_eq!(
            (p.name.as_str(), p.length()),
            ("Verse", 2 * crate::MEASURE_TICKS)
        );
        let disabled: Vec<bool> = collection.placements.iter().map(|p| p.disabled).collect();
        assert_eq!(disabled, [false, true]);
        assert_eq!(collection.render().len(), 1);
    }

    #[test]
    fn scenes_take_their_cells_and_overlapping_cells_fail() {
        let scenes = |cells| {
            json!({"patterns": [{"trackId": "t"}, {"trackId": "t"}],
                "scenes": [{"name": "A", "measures": 2, "cells": cells}]})
        };
        let made = collection(&scenes(json!([{"pattern": 0, "measure": 0},
            {"pattern": 1, "lane": 1, "measure": 1, "disabled": true}])))
        .unwrap();
        let scene = &made.scenes[0];
        let cells: Vec<_> = (scene.cells.iter())
            .map(|c| (c.pattern, c.lane, c.measure, c.disabled))
            .collect();
        let [first, second] = [0, 1].map(|i| made.patterns[i].id);
        assert_eq!((scene.name.as_str(), scene.measures), ("A", 2));
        assert_eq!(cells, [(first, 0, 0, false), (second, 1, 1, true)]);
        let overlap = scenes(json!([{"pattern": 0, "measure": 0}, {"pattern": 1, "measure": 0}]));
        assert!(collection(&overlap).is_err());
        assert!(collection(&scenes(json!([{"pattern": 2, "measure": 0}]))).is_err());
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
