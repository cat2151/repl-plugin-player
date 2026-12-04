use super::*;

#[test]
fn s01_step_count_follows_the_signature() {
    for (numerator, denominator, steps, end) in [
        (4, 4, 16, 1920),
        (3, 4, 12, 1440),
        (6, 8, 12, 1440),
        (7, 8, 14, 1680),
    ] {
        let grid = grid_with(&[(0.0, numerator, denominator)], 0.0, 480.0, 8 * BAR);
        let m = grid.measure(1).unwrap();
        assert_eq!(m.len(), steps, "{numerator}/{denominator}");
        assert_eq!((m.start, m.end), (0, end));
        assert_eq!(m.steps[1], STEP);
        let second = grid.measure(2).unwrap();
        assert_eq!(second.start, end);
        assert_eq!(second.start_beat, end as f64 / 480.0);
    }
}

#[test]
fn s01_measures_follow_signature_changes_and_a_cut_short_measure() {
    // 4/4 for two measures, 3/4 from beat 8, then 4/4 from beat 9 (cuts the 3/4 bar short).
    let grid = grid_with(
        &[(0.0, 4, 4), (8.0, 3, 4), (9.0, 4, 4)],
        0.0,
        480.0,
        8 * BAR,
    );
    let third = grid.measure(3).unwrap();
    assert_eq!((third.start_beat, third.end_beat), (8.0, 9.0));
    assert_eq!(third.len(), 4);
    let fourth = grid.measure(4).unwrap();
    assert_eq!((fourth.start_beat, fourth.len()), (9.0, 16));
    assert_eq!(grid.number_at(8.5), 3);
    assert_eq!(grid.number_at(9.0), 4);
    assert_eq!(grid.number_at(13.0), 5);
    // Measures outside the clip too: chords are placed by measure anywhere in the song.
    assert_eq!(grid.start_beat(4), 9.0);
    assert_eq!(grid.start_beat(20), 9.0 + 16.0 * 4.0);
}

#[test]
fn s01_step_ticks_scale_with_the_clip_ticks_per_beat() {
    let grid = grid_with(&[], 0.0, 240.0, 4 * 960);
    let m = grid.measure(2).unwrap();
    assert_eq!((m.start, m.end), (960, 1920));
    assert_eq!(&m.steps[..3], [960, 1020, 1080]);
    assert!(grid.on_grid(1020) && !grid.on_grid(1030));
    assert_eq!(grid.next(1030), Some(1080));
    assert_eq!(grid.previous(1030), Some(1020));
}

#[test]
fn s05_s81_a_measure_must_lie_wholly_inside_the_clip() {
    // The clip starts at beat 4 (measure 2) and is two measures long.
    let grid = grid_with(&[], 4.0, 480.0, 2 * BAR);
    assert_eq!(grid.measure(1), Err(Error::OutsideClip { measure: 1 }));
    let second = grid.measure(2).unwrap();
    assert_eq!((second.start, second.end), (0, BAR));
    assert_eq!(grid.measure(3).unwrap().end, 2 * BAR);
    assert_eq!(grid.measure(4), Err(Error::OutsideClip { measure: 4 }));
    assert_eq!(grid.measure(0), Err(Error::InvalidMeasure));
    // A clip starting mid-measure holds neither of the measures it cuts.
    let grid = grid_with(&[], 2.0, 480.0, 2 * BAR);
    assert!(grid.measure(1).is_err() && grid.measure(3).is_err());
    assert!(grid.measure(2).is_ok());
}

#[test]
fn s04_the_playing_step_comes_from_the_beat() {
    let grid = grid();
    let m = grid.measure(2).unwrap();
    assert_eq!(m.step_at(4.0), Some(0));
    assert_eq!(m.step_at(4.6), Some(2));
    assert_eq!(m.step_at(7.99), Some(15));
    assert_eq!(m.step_at(8.0), None);
    assert_eq!(m.step_at(3.9), None);
    assert_eq!(m.beat(4), 5.0);
}
