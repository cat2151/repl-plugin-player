use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

const FRAME_SECONDS: f64 = 256.0 / 24_000.0;

/// The singer and sung intervals of a generated phrase, beside it as `.singing.json`.
/// The mascot in the `builtin` DLL reads this file with its own type.
#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Singing {
    pub character: String,
    pub intervals: Vec<(f64, f64)>,
}

impl Singing {
    #[cfg(test)]
    pub(crate) fn read(path: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(path.with_extension("singing.json")).ok()?).ok()
    }

    pub(super) fn save(
        path: &Path,
        character: String,
        score: &str,
        lead: u32,
    ) -> Result<(), String> {
        let score = serde_json::from_str(score).map_err(|error| error.to_string())?;
        let intervals = note_intervals(&score, lead).ok_or("Invalid VOICEVOX note intervals")?;
        let data = serde_json::to_vec(&Self {
            character,
            intervals,
        })
        .map_err(|error| error.to_string())?;
        crate::resources::write_missing(&path.with_extension("singing.json"), &data)
    }

    #[cfg(test)]
    fn at(&self, seconds: f64) -> bool {
        let next = self.intervals.partition_point(|(_, end)| *end <= seconds);
        self.intervals
            .get(next)
            .is_some_and(|(start, _)| *start <= seconds)
    }
}

fn note_intervals(score: &Value, lead: u32) -> Option<Vec<(f64, f64)>> {
    let lead = u64::from(lead);
    let mut cursor = 0_u64;
    let mut intervals = Vec::new();
    for note in score["notes"].as_array()? {
        let end = cursor.checked_add(note["frame_length"].as_u64()?)?;
        if note["key"].is_number() && end > cursor.max(lead) {
            let seconds = |frame: u64| frame.saturating_sub(lead) as f64 * FRAME_SECONDS;
            intervals.push((seconds(cursor), seconds(end)));
        }
        cursor = end;
    }
    Some(intervals)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn notes_exclude_trimmed_lead_and_rests() {
        let score = json!({"notes":[
            {"key":null, "frame_length":20},
            {"key":60, "frame_length":15},
            {"key":null, "frame_length":5},
            {"key":62, "frame_length":20}
        ]});
        let notes = Singing {
            character: "四国めたん".into(),
            intervals: note_intervals(&score, 15).unwrap(),
        };
        for (frame, expected) in [(0, false), (5, true), (20, false), (25, true), (45, false)] {
            assert_eq!(notes.at(f64::from(frame) * FRAME_SECONDS), expected);
        }
    }
}
