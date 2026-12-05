//! Where the playhead is in what the panes show: the Song position while the Song is on the
//! timeline, and how far each sounding pattern is through. The audition and the Song start at
//! the timeline's tick 0.
use super::PatternSong;
use pattern_song::MEASURE_TICKS;

#[derive(Debug, Default, PartialEq)]
pub(super) struct Playing {
    /// Measures from the Song's start.
    pub(super) measure: Option<f32>,
    /// A pattern and its fraction, 0 to 1.
    pub(super) patterns: Vec<(u64, f32)>,
}

impl Playing {
    pub(super) fn pattern(&self, id: u64) -> Option<f32> {
        (self.patterns.iter()).find_map(|&(p, at)| (p == id).then_some(at))
    }
}

impl PatternSong {
    /// What sounds at the timeline's `tick`.
    pub(super) fn playing(&self, tick: u64) -> Playing {
        let collection = &self.collection;
        let fraction = |from: u64, length: u64| ((tick - from) % length) as f32 / length as f32;
        if let Some(audition) = &self.audition {
            let patterns = (collection.pattern(audition.pattern))
                .filter(|p| p.length() > 0)
                .map(|p| (p.id, fraction(0, p.length())));
            return Playing {
                measure: None,
                patterns: patterns.into_iter().collect(),
            };
        }
        if self.song.is_none() {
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
}

#[cfg(test)]
mod tests {
    use super::{super::Audition, *};

    /// Patterns 1 and 2 on track `t`; pattern 1 placed at measure 1 and pattern 2 at 3.
    fn song() -> PatternSong {
        let mut song = PatternSong::default();
        let lane = song.collection.lanes[0].id;
        let first = song.collection.create_pattern("t");
        let second = song.collection.create_pattern("t");
        song.collection.place(lane, 1, first).unwrap();
        song.collection.place(lane, 3, second).unwrap();
        song
    }

    #[test]
    fn nothing_plays_before_the_song_is_written_or_a_pattern_auditioned() {
        assert_eq!(song().playing(0), Playing::default());
    }

    #[test]
    fn the_song_plays_the_measure_and_the_pattern_placed_over_it() {
        let mut song = song();
        song.song = Some(super::super::song::Written::empty());
        let second = song.collection.patterns[1].id;
        let at = song.playing(2 * MEASURE_TICKS + MEASURE_TICKS / 4);
        assert_eq!(at.measure, Some(2.25));
        assert_eq!(at.patterns, [(second, 0.25)]);
        // Measure 2 has no placement.
        assert_eq!(song.playing(MEASURE_TICKS).patterns, []);
    }

    #[test]
    fn a_commented_out_placement_does_not_play() {
        let mut song = song();
        song.song = Some(super::super::song::Written::empty());
        let placement = song.collection.placements[1].id;
        song.collection.toggle_comment(placement).unwrap();
        assert_eq!(song.playing(2 * MEASURE_TICKS).patterns, []);
    }

    #[test]
    fn an_audition_wraps_around_its_pattern_and_shows_no_song_measure() {
        let mut song = song();
        let first = song.collection.patterns[0].id;
        song.audition = Some(Audition {
            pattern: first,
            clip_id: "c".into(),
            seen: None,
        });
        let at = song.playing(3 * MEASURE_TICKS + MEASURE_TICKS / 2);
        assert_eq!(at.measure, None);
        assert_eq!(at.pattern(first), Some(0.5));
    }
}
