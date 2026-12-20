use super::*;

/// Every pitch whose class is one of `classes`, highest first, as the grid lists its rows.
fn pitches(classes: &[u8]) -> Vec<u8> {
    let set = PitchClasses::of(classes.iter().copied());
    (0..=127).rev().filter(|&p| set.contains(p)).collect()
}

fn chords(list: &[(f64, &[u8])]) -> Harmony {
    Harmony {
        key: Key::default(),
        chords: list
            .iter()
            .map(|&(beat, classes)| Chord {
                beat,
                pitches: PitchClasses::of(classes.iter().copied()),
            })
            .collect(),
    }
}

#[test]
fn s11_s12_sets_cycle_and_start_at_chord() {
    assert_eq!(Set::default(), Set::Chord);
    let mut set = Set::Chromatic;
    let mut seen = Vec::new();
    for _ in 0..4 {
        set = set.next();
        seen.push(set);
    }
    assert_eq!(seen, [Set::Scale, Set::Penta, Set::Chord, Set::Chromatic]);
}

#[test]
fn s10_s16_without_key_or_chord_rows_follow_c_major_and_chord_shows_the_pentatonic() {
    let grid = grid();
    let m = grid.measure(1).unwrap();
    let harmony = Harmony::default();
    let rows = |set| layout(&m, &[], &harmony, set).rows;
    assert_eq!(rows(Set::Chromatic), (0..=127).rev().collect::<Vec<u8>>());
    assert_eq!(rows(Set::Scale), pitches(&[0, 2, 4, 5, 7, 9, 11]));
    assert_eq!(rows(Set::Penta), pitches(&[0, 2, 4, 7, 9]));
    assert_eq!(rows(Set::Chord), pitches(&[0, 2, 4, 7, 9]));
    let minor = Harmony {
        key: Key {
            tonic: 9,
            minor: true,
        },
        chords: vec![],
    };
    assert_eq!(
        layout(&m, &[], &minor, Set::Scale).rows,
        pitches(&[9, 11, 0, 2, 4, 5, 7])
    );
    assert_eq!(
        layout(&m, &[], &minor, Set::Penta).rows,
        pitches(&[9, 0, 2, 4, 7])
    );
}

#[test]
fn s13_s15_chord_rows_join_both_chords_and_each_column_follows_its_beat() {
    // C on beats 1-2, F on beats 3-4.
    let grid = grid();
    let m = grid.measure(1).unwrap();
    let harmony = chords(&[(0.0, &[0, 4, 7]), (2.0, &[5, 9, 0])]);
    let l = layout(&m, &[], &harmony, Set::Chord);
    assert_eq!(l.rows, pitches(&[0, 4, 7, 5, 9]));
    for step in [0, 7] {
        assert!(!l.outside(64, step, EMPTY) && !l.outside(60, step, EMPTY));
        assert!(l.outside(65, step, EMPTY) && l.outside(69, step, EMPTY));
    }
    for step in [8, 15] {
        assert!(l.outside(64, step, EMPTY) && l.outside(67, step, EMPTY));
        assert!(!l.outside(65, step, EMPTY) && !l.outside(60, step, EMPTY));
    }
    // A cell holding a note is never darkened.
    assert!(!l.outside(65, 0, HEAD));
    // The chord before the measure still counts; the next measure reads its own beats.
    let second = grid.measure(2).unwrap();
    assert_eq!(
        layout(&second, &[], &harmony, Set::Chord).rows,
        pitches(&[5, 9, 0])
    );
    let chromatic = layout(&m, &[], &harmony, Set::Chromatic);
    assert!(!chromatic.outside(65, 0, EMPTY) && !chromatic.outside(61, 8, EMPTY));
}

#[test]
fn s14_a_note_in_the_measure_keeps_its_row_outside_the_set() {
    let grid = grid();
    let m = grid.measure(1).unwrap();
    let harmony = chords(&[(0.0, &[0, 4, 7])]);
    let events = clip(&[(61, 4 * STEP, 5 * STEP), (62, BAR, BAR + STEP)]);
    let rows = layout(&m, &notes(&events), &harmony, Set::Chord).rows;
    assert!(rows.contains(&61));
    // Notes of other measures and other octaves do not add rows.
    assert!(!rows.contains(&73) && !rows.contains(&62));
    assert_eq!(rows.len(), pitches(&[0, 4, 7]).len() + 1);
}

#[test]
fn s18_the_tonic_divides_octaves() {
    let grid = grid();
    let m = grid.measure(1).unwrap();
    let harmony = Harmony {
        key: Key {
            tonic: 14,
            minor: false,
        },
        chords: vec![],
    };
    assert_eq!(layout(&m, &[], &harmony, Set::Chord).tonic, Some(2));
}

#[test]
fn listed_rows_are_the_list_and_the_notes_of_every_measure() {
    let grid = grid();
    let m = grid.measure(1).unwrap();
    let events = clip(&[(42, 0, STEP), (61, BAR, BAR + STEP)]);
    let l = listed(&m, &notes(&events), |p| [36, 38, 42].contains(&p));
    assert_eq!(l.rows, [61, 42, 38, 36]);
    assert_eq!(l.tonic, None);
    assert!((0..16).all(|step| !l.outside(61, step, EMPTY)));
}

#[test]
fn s31_s34_s42_cursor_lands_on_the_nearest_shown_row() {
    let scale = pitches(&[0, 2, 4, 5, 7, 9, 11]);
    // C#4 between C4 and D4: the lower wins.
    assert_eq!(nearest(&scale, 61), Some(60));
    assert_eq!(octave(&scale, 61, true), Some(72));
    assert_eq!(octave(&scale, 66, false), Some(53));
    assert_eq!(octave(&scale, 127, true), Some(127));
    assert_eq!(move_row(&scale, 60, 1), Some(59));
    assert_eq!(move_row(&scale, 60, -1), Some(62));
    assert_eq!(move_row(&scale, 127, -1), Some(127));
    assert_eq!(move_row(&scale, 0, 1), Some(0));
    assert_eq!(initial_pitch(&scale, &[]), Some(60));
    let events = clip(&[(50, 0, STEP), (70, STEP, 2 * STEP)]);
    assert_eq!(initial_pitch(&scale, &notes(&events)), Some(60));
    let events = clip(&[(64, 0, STEP), (72, STEP, 2 * STEP)]);
    assert_eq!(initial_pitch(&scale, &notes(&events)), Some(67));
}

#[test]
fn s17_s19_labels() {
    assert_eq!(name(60), "C4");
    assert_eq!(name(61), "C#4");
    assert_eq!(name(0), "C-1");
    assert_eq!(name(127), "G9");
    assert!(black(61) && black(70) && !black(60) && !black(64));
}
