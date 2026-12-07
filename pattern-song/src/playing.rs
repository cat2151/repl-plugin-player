//! Where the playhead is in what the panes show: the Song position while the Song is on the
//! timeline, and how far each sounding pattern is through. The audition and the Song start at
//! the timeline's tick 0.
use crate::{Collection, MEASURE_TICKS};

#[derive(Debug, Default, PartialEq)]
pub struct Playing {
    /// Measures from the Song's start.
    pub measure: Option<f32>,
    /// A pattern and its fraction, 0 to 1.
    pub patterns: Vec<(u64, f32)>,
}

impl Playing {
    pub fn pattern(&self, id: u64) -> Option<f32> {
        (self.patterns.iter()).find_map(|&(p, at)| (p == id).then_some(at))
    }
}

/// What sounds at the timeline's `tick`, while `auditioning` loops alone or, when `song_on`,
/// the Song is on the timeline.
pub fn playing(
    collection: &Collection,
    auditioning: Option<u64>,
    song_on: bool,
    tick: u64,
) -> Playing {
    let fraction = |from: u64, length: u64| ((tick - from) % length) as f32 / length as f32;
    if let Some(audition) = auditioning {
        let patterns = (collection.pattern(audition))
            .filter(|p| p.length() > 0)
            .map(|p| (p.id, fraction(0, p.length())));
        return Playing {
            measure: None,
            patterns: patterns.into_iter().collect(),
        };
    }
    if !song_on {
        return Playing::default();
    }
    let patterns = (collection.placements.iter())
        .filter(|placement| !placement.disabled)
        .filter_map(|placement| {
            let pattern = collection.pattern(placement.pattern)?;
            let start = u64::from(placement.measure - 1) * MEASURE_TICKS;
            let length = pattern.length();
            (start..start + length)
                .contains(&tick)
                .then(|| (pattern.id, fraction(start, length)))
        })
        .collect();
    Playing {
        measure: Some(tick as f32 / MEASURE_TICKS as f32),
        patterns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Patterns 1 and 2 on track `t`; pattern 1 placed at measure 1 and pattern 2 at 3.
    fn song() -> Collection {
        let mut collection = Collection::default();
        collection.add_lane();
        let lane = collection.lanes[0].id;
        let first = collection.create_pattern("t");
        let second = collection.create_pattern("t");
        collection.place(lane, 1, first).unwrap();
        collection.place(lane, 3, second).unwrap();
        collection
    }

    #[test]
    fn nothing_plays_before_the_song_is_written_or_a_pattern_auditioned() {
        assert_eq!(playing(&song(), None, false, 0), Playing::default());
    }

    #[test]
    fn the_song_plays_the_measure_and_the_pattern_placed_over_it() {
        let song = song();
        let second = song.patterns[1].id;
        let at = playing(&song, None, true, 2 * MEASURE_TICKS + MEASURE_TICKS / 4);
        assert_eq!(at.measure, Some(2.25));
        assert_eq!(at.patterns, [(second, 0.25)]);
        // Measure 2 has no placement.
        assert_eq!(playing(&song, None, true, MEASURE_TICKS).patterns, []);
    }

    #[test]
    fn a_commented_out_placement_does_not_play() {
        let mut song = song();
        let placement = song.placements[1].id;
        song.toggle_comment(placement).unwrap();
        assert_eq!(playing(&song, None, true, 2 * MEASURE_TICKS).patterns, []);
    }

    #[test]
    fn an_audition_wraps_around_its_pattern_and_shows_no_song_measure() {
        let song = song();
        let first = song.patterns[0].id;
        let at = playing(
            &song,
            Some(first),
            false,
            3 * MEASURE_TICKS + MEASURE_TICKS / 2,
        );
        assert_eq!(at.measure, None);
        assert_eq!(at.pattern(first), Some(0.5));
    }
}
