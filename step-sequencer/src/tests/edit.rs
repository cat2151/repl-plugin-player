use super::*;

fn toggled(grid: &Grid, events: &[Event], number: u32, pitch: u8, step: usize) -> Vec<Event> {
    let (edit, _) = toggle(events, &grid.measure(number).unwrap(), pitch, step).unwrap();
    edit.apply(events)
}

fn resized(grid: &Grid, events: &[Event], number: u32, step: usize, length: Length) -> Vec<Event> {
    let m = grid.measure(number).unwrap();
    resize(grid, events, &m, C4, step, length)
        .unwrap()
        .apply(events)
}

#[test]
fn s32_s55_toggle_places_one_midi2_step_at_velocity_100_and_removes_it() {
    for numerator in [4, 3] {
        let grid = grid_with(&[(0.0, numerator, 4)], 0.0, 480.0, 8 * BAR);
        let (edit, how) = toggle(&[], &grid.measure(1).unwrap(), C4, 2).unwrap();
        assert_eq!(how, Toggled::Placed);
        assert!(edit.remove.is_empty());
        assert_eq!(
            edit.add,
            [
                Event {
                    tick: 240,
                    words: vec![0x4090_3C00, 51200 << 16]
                },
                Event {
                    tick: 360,
                    words: vec![0x4080_3C00, 0]
                },
            ]
        );
        let events = edit.apply(&[]);
        let mut expected = vec![EMPTY; numerator as usize * 4];
        expected[2] = HEAD;
        assert_eq!(row(&grid, &events, 1, C4), expected);
        assert_eq!(
            row(&grid, &events, 1, C4 + 1),
            vec![EMPTY; numerator as usize * 4]
        );
        let (edit, how) = toggle(&events, &grid.measure(1).unwrap(), C4, 2).unwrap();
        assert_eq!(how, Toggled::Removed);
        assert_eq!(edit.remove, [1, 0]);
        assert!(edit.apply(&events).is_empty());
    }
}

#[test]
fn s32_s56_toggle_on_a_continuation_or_an_off_grid_note_removes_the_whole_note() {
    let grid = grid();
    let events = clip(&[(C4, 0, 3 * STEP)]);
    assert_eq!(spans(&toggled(&grid, &events, 1, C4, 2), C4), []);
    let events = vec![midi1(130, 0x93, C4, 90), midi1(300, 0x83, C4, 0)];
    assert_eq!(spans(&toggled(&grid, &events, 1, C4, 2), C4), []);
}

#[test]
fn s55_new_notes_use_the_group_and_channel_of_the_clips_first_note() {
    let grid = grid();
    let events = vec![midi1(1000, 0x95, 70, 100), midi1(1100, 0x85, 70, 0)];
    let (edit, _) = toggle(&events, &grid.measure(1).unwrap(), C4, 0).unwrap();
    assert_eq!(edit.add[0].words[0], 0x4095_3C00);
    assert_eq!(edit.add[1].words[0], 0x4085_3C00);
    let events = vec![Event {
        tick: 0,
        words: vec![0x4392_4000, 1 << 16],
    }];
    let (edit, _) = toggle(&events, &grid.measure(1).unwrap(), C4, 0).unwrap();
    assert_eq!(edit.add[0].words[0], 0x4392_3C00);
}

#[test]
fn s54_adjacent_same_pitch_notes_put_the_note_off_first() {
    let grid = grid();
    let events = toggled(&grid, &[], 1, C4, 0);
    let (edit, _) = toggle(&events, &grid.measure(1).unwrap(), C4, 1).unwrap();
    assert_eq!(
        edit.add
            .iter()
            .map(|e| e.words[0] >> 20 & 15)
            .collect::<Vec<_>>(),
        [9, 8]
    );
    let events = edit.apply(&events);
    assert_eq!(spans(&events, C4), [(0, STEP), (STEP, 2 * STEP)]);
    // Placing the earlier note second adds its Note Off where the later Note On already is:
    // that Note On is removed and added again behind the Note Off.
    let later = toggled(&grid, &[], 1, C4, 1);
    let (edit, _) = toggle(&later, &grid.measure(1).unwrap(), C4, 0).unwrap();
    assert_eq!(edit.remove, [0]);
    let order: Vec<_> = edit
        .add
        .iter()
        .map(|e| (e.tick, e.words[0] >> 20 & 15))
        .collect();
    assert_eq!(order, [(0, 9), (STEP, 8), (STEP, 9)]);
    let events = edit.apply(&later);
    let at: Vec<_> = events
        .iter()
        .filter(|e| e.tick == STEP)
        .map(|e| e.words[0] >> 20 & 15)
        .collect();
    assert_eq!(at, [8, 9]);
    assert_eq!(spans(&events, C4), [(0, STEP), (STEP, 2 * STEP)]);
    assert_eq!(&row(&grid, &events, 1, C4)[..3], [HEAD, HEAD, EMPTY]);
}

#[test]
fn s50_extending_stops_at_the_next_head_of_the_same_pitch() {
    let grid = grid();
    let events = clip(&[
        (C4, 0, STEP),
        (C4, 2 * STEP, 3 * STEP),
        (C4 + 1, STEP, 2 * STEP),
    ]);
    let events = resized(&grid, &events, 1, 0, Length::Longer);
    assert_eq!(spans(&events, C4), [(0, 2 * STEP), (2 * STEP, 3 * STEP)]);
    let after = resized(&grid, &events, 1, 1, Length::Longer);
    assert_eq!(spans(&after, C4), spans(&events, C4));
    assert_eq!(&row(&grid, &after, 1, C4)[..4], [HEAD, CONT, HEAD, EMPTY]);
}

#[test]
fn s50_s51_extend_across_the_bar_and_shrink_from_the_next_bar() {
    for numerator in [4u32, 3] {
        let bar = u64::from(numerator) * 480;
        let grid = grid_with(&[(0.0, numerator, 4)], 0.0, 480.0, 4 * bar);
        let last = numerator as usize * 4 - 1;
        let mut events = toggled(&grid, &[], 1, C4, last);
        events = resized(&grid, &events, 1, last, Length::Longer);
        events = resized(&grid, &events, 2, 0, Length::Longer);
        assert_eq!(spans(&events, C4), [(bar - STEP, bar + 2 * STEP)]);
        assert_eq!(row(&grid, &events, 1, C4)[last], HEAD);
        assert_eq!(&row(&grid, &events, 2, C4)[..3], [CONT, CONT, EMPTY]);
        events = resized(&grid, &events, 2, 1, Length::Shorter);
        events = resized(&grid, &events, 2, 0, Length::Shorter);
        assert_eq!(spans(&events, C4), [(bar - STEP, bar)]);
    }
}

#[test]
fn s50_extending_stops_at_the_clip_end() {
    let grid = grid_with(&[], 0.0, 480.0, BAR);
    let events = toggled(&grid, &[], 1, C4, 15);
    let edit = resize(
        &grid,
        &events,
        &grid.measure(1).unwrap(),
        C4,
        15,
        Length::Longer,
    )
    .unwrap();
    assert!(edit.is_empty());
}

#[test]
fn s51_shrinking_keeps_at_least_one_step_and_an_empty_step_does_nothing() {
    let grid = grid();
    let events = toggled(&grid, &[], 1, C4, 5);
    let m = grid.measure(1).unwrap();
    assert!(resize(&grid, &events, &m, C4, 5, Length::Shorter)
        .unwrap()
        .is_empty());
    assert!(resize(&grid, &events, &m, C4, 9, Length::Shorter)
        .unwrap()
        .is_empty());
    assert!(resize(&grid, &events, &m, C4, 9, Length::Longer)
        .unwrap()
        .is_empty());
}

#[test]
fn s52_off_grid_notes_show_marked_and_snap_only_their_end() {
    let grid = grid();
    let events = vec![midi1(130, 0x93, C4, 90), midi1(300, 0x83, C4, 0)];
    let off = [
        EMPTY,
        Cell::Head { aligned: false },
        Cell::Continuation { aligned: false },
        EMPTY,
    ];
    assert_eq!(&row(&grid, &events, 1, C4)[..4], off);
    let events = resized(&grid, &events, 1, 2, Length::Longer);
    assert_eq!(spans(&events, C4), [(130, 3 * STEP)]);
    // The moved Note Off keeps the note's own words (MIDI 1.0, channel 3).
    assert!(events.iter().all(|e| e.words[0] >> 16 & 15 == 3));
    let events = resized(&grid, &events, 1, 2, Length::Shorter);
    assert_eq!(spans(&events, C4), [(130, 2 * STEP)]);
    assert_eq!(&row(&grid, &events, 1, C4)[..3], [EMPTY, off[1], EMPTY]);
    let events = resized(&grid, &events, 1, 1, Length::Shorter);
    assert_eq!(spans(&events, C4), [(130, 2 * STEP)]);
    // An end inside a step snaps back to the boundary below.
    let late = vec![midi1(0, 0x90, C4, 80), midi1(300, 0x80, C4, 0)];
    assert_eq!(
        spans(&resized(&grid, &late, 1, 0, Length::Shorter), C4),
        [(0, 2 * STEP)]
    );
}

#[test]
fn s53_a_change_that_re_pairs_overlapping_notes_is_refused() {
    let grid = grid();
    // Two overlapping C4 notes from recorded input: 0..300 and 200..500 (first Off at 300).
    let events = vec![
        midi1(0, 0x90, C4, 80),
        midi1(200, 0x90, C4, 80),
        midi1(300, 0x80, C4, 0),
        midi1(500, 0x80, C4, 0),
    ];
    assert_eq!(spans(&events, C4), [(0, 300), (200, 500)]);
    // Shrinking the second note to 240 puts its Note Off before the first note's, so the
    // first Note Off would end the first note at 240 instead.
    let m = grid.measure(1).unwrap();
    let result = resize_to(&grid, &events, &m, C4, 3, 1);
    assert_eq!(result, Err(Error::Overlap));
    // Down to 360 is fine.
    let after = resize_to(&grid, &events, &m, C4, 3, 2)
        .unwrap()
        .apply(&events);
    assert_eq!(spans(&after, C4), [(0, 300), (200, 360)]);
    assert_eq!(
        Error::Overlap.to_string(),
        "Overlaps another note of the same pitch"
    );
}

#[test]
fn s56_s57_other_events_stay_and_never_show() {
    let grid = grid();
    let flex = Event {
        tick: 0,
        words: vec![0xD010_0103, 0x4142_4344, 0, 0],
    };
    let noop = Event {
        tick: 4 * BAR,
        words: vec![0],
    };
    let cc = midi1(0, 0xB0, 7, 100);
    let events = vec![flex.clone(), cc.clone(), noop.clone()];
    assert!(row(&grid, &events, 1, 7).iter().all(|c| *c == EMPTY));
    let (edit, _) = toggle(&events, &grid.measure(1).unwrap(), C4, 0).unwrap();
    assert!(edit.remove.is_empty());
    let events = edit.apply(&events);
    let (edit, _) = toggle(&events, &grid.measure(1).unwrap(), C4, 0).unwrap();
    let after = edit.apply(&events);
    assert_eq!(after, [flex, cc, noop]);
}

#[test]
fn midi1_velocity_zero_note_on_ends_a_note() {
    let events = vec![midi1(0, 0x90, C4, 100), midi1(240, 0x90, C4, 0)];
    assert_eq!(spans(&events, C4), [(0, 240)]);
    let grid = grid();
    let m = grid.measure(1).unwrap();
    assert_eq!(toggle(&events, &m, C4, 16), Err(Error::InvalidStep));
    assert_eq!(toggle(&events, &m, 128, 0), Err(Error::InvalidPitch));
}

fn drawn(
    grid: &Grid,
    events: &[Event],
    rows: &[u8],
    points: &[(u8, usize)],
) -> Vec<(u8, u64, u64)> {
    let m = grid.measure(1).unwrap();
    let after = draw(grid, events, &m, rows, points).unwrap().apply(events);
    notes(&after)
        .iter()
        .map(|n| (n.pitch, n.start, n.end))
        .collect()
}

fn chromatic() -> Vec<u8> {
    (0..=127).rev().collect()
}

#[test]
fn s61_horizontal_drawing_joins_one_note() {
    assert_eq!(
        drawn(&grid(), &[], &chromatic(), &[(C4, 0), (C4, 4)]),
        [(C4, 0, 600)]
    );
}

#[test]
fn s61_diagonal_drawing_fills_skipped_steps_on_interpolated_rows() {
    let notes = drawn(&grid(), &[], &chromatic(), &[(60, 0), (64, 4)]);
    assert_eq!(
        notes,
        [
            (60, 0, 120),
            (61, 120, 240),
            (62, 240, 360),
            (63, 360, 480),
            (64, 480, 600)
        ]
    );
    // Interpolation walks the shown rows, not the pitches.
    let penta = [72, 69, 67, 64, 62, 60];
    let notes = drawn(&grid(), &[], &penta, &[(60, 0), (67, 3)]);
    assert_eq!(
        notes,
        [(60, 0, 120), (62, 120, 240), (64, 240, 360), (67, 360, 480)]
    );
}

#[test]
fn s61_drawing_keeps_existing_notes_and_reverse_drawing_joins() {
    let grid = grid();
    let events = clip(&[(C4, 2 * STEP, 3 * STEP)]);
    let notes = drawn(&grid, &events, &chromatic(), &[(C4, 0), (C4, 4)]);
    assert_eq!(notes, [(C4, 0, 240), (C4, 240, 360), (C4, 360, 600)]);
    assert_eq!(
        drawn(&grid, &[], &chromatic(), &[(62, 4), (62, 0)]),
        [(62, 0, 600)]
    );
}

#[test]
fn s62_a_drawing_is_one_edit() {
    let grid = grid();
    let m = grid.measure(1).unwrap();
    let edit = draw(&grid, &[], &m, &chromatic(), &[(60, 0), (64, 4)]).unwrap();
    assert_eq!(edit.add.len(), 10);
    assert!(edit.remove.is_empty());
}

#[test]
fn s63_resize_to_extends_shortens_and_stops_like_extend() {
    let grid = grid();
    let m = grid.measure(1).unwrap();
    let events = clip(&[(C4, 0, STEP)]);
    let longer = resize_to(&grid, &events, &m, C4, 0, 4)
        .unwrap()
        .apply(&events);
    assert_eq!(spans(&longer, C4), [(0, 600)]);
    let shorter = resize_to(&grid, &longer, &m, C4, 4, 0)
        .unwrap()
        .apply(&longer);
    assert_eq!(spans(&shorter, C4), [(0, STEP)]);
    let events = clip(&[(C4, 0, STEP), (C4, 6 * STEP, 7 * STEP)]);
    let after = resize_to(&grid, &events, &m, C4, 0, 8)
        .unwrap()
        .apply(&events);
    assert_eq!(spans(&after, C4), [(0, 6 * STEP), (6 * STEP, 7 * STEP)]);
    let short = grid_with(&[], 0.0, 480.0, BAR);
    let m = short.measure(1).unwrap();
    let events = clip(&[(C4, 6 * STEP, 7 * STEP)]);
    let after = resize_to(&short, &events, &m, C4, 6, 15)
        .unwrap()
        .apply(&events);
    assert_eq!(spans(&after, C4), [(6 * STEP, BAR)]);
}

#[test]
fn s01_s50_edits_follow_a_clip_with_240_ticks_per_beat() {
    let grid = grid_with(&[], 0.0, 240.0, 4 * 960);
    let events = toggled(&grid, &[], 2, C4, 1);
    assert_eq!(spans(&events, C4), [(1020, 1080)]);
    let events = resized(&grid, &events, 2, 1, Length::Longer);
    assert_eq!(spans(&events, C4), [(1020, 1140)]);
}

#[test]
fn s54_many_toggles_and_extends_keep_every_note_paired() {
    let grid = grid();
    let mut events = vec![Event {
        tick: 4 * BAR,
        words: vec![0],
    }];
    let mut seed = 7u32;
    for _ in 0..400 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let pitch = 60 + (seed >> 16) as u8 % 3;
        let step = (seed >> 20) as usize % 16;
        let number = 1 + (seed >> 8) % 2;
        let m = grid.measure(number).unwrap();
        if seed & 1 == 0 {
            let (edit, how) = toggle(&events, &m, pitch, step).unwrap();
            events = edit.apply(&events);
            let cell = cells(&grid, &notes(&events), &m, pitch)[step];
            assert_eq!(
                how == Toggled::Placed,
                cell == HEAD,
                "{pitch} {number} {step}"
            );
        } else {
            let length = if seed & 2 == 0 {
                Length::Longer
            } else {
                Length::Shorter
            };
            events = resize(&grid, &events, &m, pitch, step, length)
                .unwrap()
                .apply(&events);
        }
        let ons = events
            .iter()
            .filter(|e| ump::voice(&e.words).is_some_and(|v| v.on))
            .count();
        assert_eq!(notes(&events).len(), ons);
        assert_eq!(events.last().unwrap().words, [0]);
    }
}
