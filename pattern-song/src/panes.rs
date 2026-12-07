//! What the Pattern list and Song panes show that is worked out from the patterns, Scenes and the
//! timeline: the patterns, lanes and placements, the rows' tracks that can go, and why a Song
//! edit failed.
use crate::{Collection, Error, Playing, MEASURE_TICKS};
use repl_extension_api::pattern_song as api;
use timeline_view::projection::View;

/// The patterns with their notes in measures, and how far `playing` is through each.
pub fn pattern_entries(collection: &Collection, playing: &Playing) -> Vec<api::PatternEntry> {
    (collection.patterns.iter())
        .map(|p| api::PatternEntry {
            id: p.id,
            track_id: p.container.clone(),
            name: p.name.clone(),
            measures: p.meters.len() as u32,
            notes: (p.notes().into_iter())
                .map(|n| api::PatternNote {
                    pitch: n.pitch,
                    start: n.start as f32 / MEASURE_TICKS as f32,
                    end: n.end as f32 / MEASURE_TICKS as f32,
                })
                .collect(),
            playing: playing.pattern(p.id),
        })
        .collect()
}

/// The Scenes, and how far `playing` is through the one on the timeline.
pub fn scene_entries(collection: &Collection, playing: &Playing) -> Vec<api::SceneEntry> {
    (collection.scenes.iter())
        .map(|s| api::SceneEntry {
            id: s.id,
            name: s.name.clone(),
            measures: s.measures,
            playing: (playing.scene).and_then(|(id, at)| (id == s.id).then_some(at)),
        })
        .collect()
}

pub fn lane_entries(collection: &Collection) -> Vec<api::LaneEntry> {
    (collection.lanes.iter())
        .map(|l| api::LaneEntry {
            id: l.id,
            name: l.name.clone(),
        })
        .collect()
}

/// The placements whose pattern is there, each as long as its pattern.
pub fn placement_entries(collection: &Collection) -> Vec<api::PlacementEntry> {
    (collection.placements.iter())
        .filter_map(|p| {
            let pattern = collection.pattern(p.pattern)?;
            Some(api::PlacementEntry {
                id: p.id,
                lane: p.lane,
                pattern: p.pattern,
                measure: p.measure,
                measures: pattern.meters.len() as u32,
                disabled: p.disabled,
            })
        })
        .collect()
}

/// The rows' tracks (`track_ids`) with no pattern and no clip on the timeline, while there are
/// two rows or more: the last row stays.
pub fn removable(track_ids: &[&str], view: Option<&View>, collection: &Collection) -> Vec<String> {
    if track_ids.len() < 2 {
        return Vec::new();
    }
    let clipped = |id: &str| {
        (view.into_iter().flat_map(|v| &v.tracks)).any(|t| t.id == id && !t.clips.is_empty())
    };
    let patterned = |id: &str| collection.patterns.iter().any(|p| p.container == id);
    (track_ids.iter())
        .filter(|id| !clipped(id) && !patterned(id))
        .map(|id| id.to_string())
        .collect()
}

/// A Song edit whose failure the Song pane shows.
#[derive(Clone, Copy)]
pub enum Edit {
    Place,
    Move,
    Remove,
}

/// The locale key of why `edit` failed, worded as cat-smf-editor words it.
pub fn error_key(edit: Edit, error: Error) -> &'static str {
    match (edit, error) {
        (Edit::Move, Error::Overlap) => "song_error_destination_used",
        (_, Error::Overlap) => "song_error_overlap",
        (_, Error::UnknownPattern) => "song_error_missing_pattern",
        (_, Error::UnknownPlacement) => "song_error_missing_placement",
        (Edit::Move, Error::UnknownLane) => "song_error_destination_lane",
        (_, Error::UnknownLane | Error::InvalidMeasure) => "song_error_lane_or_measure",
    }
}
