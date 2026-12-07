//! Where the playhead is in what the panes show: the Song position while the Song is on the
//! timeline, how far a Scene on it is through, and how far each sounding pattern is through.
//! The audition, the Song and a Scene start at the timeline's tick 0.
use crate::{Collection, MEASURE_TICKS};

#[derive(Debug, Default, PartialEq)]
pub struct Playing {
    /// Measures from the Song's start.
    pub measure: Option<f32>,
    /// A pattern and its fraction, 0 to 1.
    pub patterns: Vec<(u64, f32)>,
    /// The Scene on the timeline and its fraction, 0 to 1.
    pub scene: Option<(u64, f32)>,
}

impl Playing {
    pub fn pattern(&self, id: u64) -> Option<f32> {
        (self.patterns.iter()).find_map(|&(p, at)| (p == id).then_some(at))
    }
}

/// What is on the timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sounding {
    Nothing,
    /// A pattern looping alone.
    Audition(u64),
    Song,
    /// A Scene looping alone.
    Scene(u64),
}

/// What sounds at the timeline's `tick` while `sounding` is on the timeline.
pub fn playing(collection: &Collection, sounding: Sounding, tick: u64) -> Playing {
    let fraction = |from: u64, length: u64| ((tick - from) % length) as f32 / length as f32;
    // The patterns `(start tick, pattern)` place, and how far the tick is through each.
    let through = |placed: Vec<(u64, u64)>| -> Vec<(u64, f32)> {
        (placed.into_iter())
            .filter_map(|(start, pattern)| {
                let pattern = collection.pattern(pattern)?;
                let length = pattern.length();
                (start..start + length)
                    .contains(&tick)
                    .then(|| (pattern.id, fraction(start, length)))
            })
            .collect()
    };
    match sounding {
        Sounding::Nothing => Playing::default(),
        Sounding::Audition(audition) => {
            let patterns = (collection.pattern(audition))
                .filter(|p| p.length() > 0)
                .map(|p| (p.id, fraction(0, p.length())));
            Playing {
                patterns: patterns.into_iter().collect(),
                ..Default::default()
            }
        }
        Sounding::Song => {
            let placed = (collection.placements.iter())
                .filter(|placement| !placement.disabled)
                .map(|p| (u64::from(p.measure - 1) * MEASURE_TICKS, p.pattern))
                .collect();
            Playing {
                measure: Some(tick as f32 / MEASURE_TICKS as f32),
                patterns: through(placed),
                scene: None,
            }
        }
        Sounding::Scene(id) => {
            let Some(scene) = collection.scene(id).filter(|s| s.length() > 0) else {
                return Playing::default();
            };
            let placed = (scene.cells.iter())
                .filter(|cell| !cell.disabled)
                .map(|c| (u64::from(c.measure) * MEASURE_TICKS, c.pattern))
                .collect();
            Playing {
                measure: None,
                patterns: through(placed),
                scene: Some((id, fraction(0, scene.length()))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SceneCell;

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
        assert_eq!(playing(&song(), Sounding::Nothing, 0), Playing::default());
    }

    #[test]
    fn the_song_plays_the_measure_and_the_pattern_placed_over_it() {
        let song = song();
        let second = song.patterns[1].id;
        let at = playing(&song, Sounding::Song, 2 * MEASURE_TICKS + MEASURE_TICKS / 4);
        assert_eq!(at.measure, Some(2.25));
        assert_eq!(at.patterns, [(second, 0.25)]);
        // Measure 2 has no placement.
        assert_eq!(playing(&song, Sounding::Song, MEASURE_TICKS).patterns, []);
    }

    #[test]
    fn a_commented_out_placement_does_not_play() {
        let mut song = song();
        let placement = song.placements[1].id;
        song.toggle_comment(placement).unwrap();
        let at = playing(&song, Sounding::Song, 2 * MEASURE_TICKS);
        assert_eq!(at.patterns, []);
    }

    #[test]
    fn an_audition_wraps_around_its_pattern_and_shows_no_song_measure() {
        let song = song();
        let first = song.patterns[0].id;
        let tick = 3 * MEASURE_TICKS + MEASURE_TICKS / 2;
        let at = playing(&song, Sounding::Audition(first), tick);
        assert_eq!(at.measure, None);
        assert_eq!(at.pattern(first), Some(0.5));
    }

    #[test]
    fn a_scene_plays_its_cell_over_the_tick_and_shows_no_song_measure() {
        let mut song = song();
        let second = song.patterns[1].id;
        let cell = SceneCell {
            id: 0,
            lane: 0,
            measure: 1,
            pattern: second,
            disabled: false,
        };
        let scene = song.add_scene("A", 2, [cell]).unwrap();
        let at = playing(
            &song,
            Sounding::Scene(scene),
            MEASURE_TICKS + MEASURE_TICKS / 2,
        );
        assert_eq!(at.measure, None);
        assert_eq!(at.patterns, [(second, 0.5)]);
        assert_eq!(at.scene, Some((scene, 0.75)));
    }
}
