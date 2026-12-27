use super::super::Pane;
use super::*;
use crate::{Event, Meter, MEASURE_TICKS};

const STEP: u64 = MEASURE_TICKS / 16;

/// A four-measure pattern with `pitch` held through the third measure's first step.
fn pattern(id: u64, pitch: u32) -> Pattern {
    let start = 2 * MEASURE_TICKS;
    Pattern {
        id,
        container: "track_0".into(),
        name: format!("Pattern {id}"),
        meters: vec![Meter::FOUR_FOUR; 4],
        events: vec![
            Event {
                tick: start,
                words: vec![0x4090_0000 | pitch << 8, 0xc800_0000],
            },
            Event {
                tick: start + STEP,
                words: vec![0x4080_0000 | pitch << 8, 0],
            },
        ],
    }
}

/// The `(pitch, step)` of each note head.
fn heads(view: &View) -> Vec<(u8, usize)> {
    let rows = view.grid.rows.iter();
    rows.flat_map(|row| {
        let heads = row.cells.iter().enumerate();
        heads
            .filter(|(_, cell)| matches!(cell, api::Cell::Head { .. }))
            .map(move |(step, _)| (row.pitch, step))
    })
    .collect()
}

#[test]
fn every_measure_is_one_row_of_steps_with_its_notes_where_they_are() {
    let mut pane = Pane::default();
    pane.open(1);
    let shown = view(&mut pane, &pattern(1, 64), None, None);
    assert_eq!(shown.grid.steps, 64);
    assert_eq!(shown.bars, [0, 16, 32, 48]);
    assert_eq!(heads(&shown), [(64, 32)]);
    assert!(shown.grid.rows.iter().all(|row| row.cells.len() == 64));
    // The cursor starts on the pattern's notes, at its first step.
    assert_eq!(shown.grid.cursor, (64, 0));
    assert_eq!(shown.rows, api::RowSet::Chord);
}

#[test]
fn another_pattern_shows_its_own_notes() {
    let mut pane = Pane::default();
    let (a, b) = (pattern(1, 64), pattern(2, 67));
    let mut shown = |p: &Pattern| {
        pane.open(p.id);
        heads(&view(&mut pane, p, None, None))
    };
    assert_eq!(shown(&a), [(64, 32)]);
    assert_eq!(shown(&b), [(67, 32)]);
    assert_eq!(shown(&a), [(64, 32)]);
}

#[test]
fn the_playhead_is_in_the_step_of_its_tick() {
    let mut pane = Pane::default();
    let p = pattern(1, 64);
    let at = |pane: &mut Pane, tick| view(pane, &p, None, Some(tick)).grid.playing;
    assert_eq!(at(&mut pane, 0), Some(0));
    assert_eq!(at(&mut pane, 2 * MEASURE_TICKS + STEP / 2), Some(32));
    assert_eq!(at(&mut pane, 4 * MEASURE_TICKS - 1), Some(63));
    assert_eq!(at(&mut pane, 4 * MEASURE_TICKS), None);
}

#[test]
fn a_drag_in_progress_is_shown_across_a_measure_without_changing_the_pattern() {
    let mut pane = Pane::default();
    let p = pattern(1, 64);
    let drag = api::Gesture::Draw(vec![(60, 14), (60, 18)]);
    let shown = view(&mut pane, &p, Some(&drag), None);
    let c4 = shown.grid.rows.iter().find(|row| row.pitch == 60).unwrap();
    assert!(matches!(c4.cells[14], api::Cell::Head { .. }));
    assert!((15..=18).all(|step| matches!(c4.cells[step], api::Cell::Continuation { .. })));
    assert_eq!(shown.grid.cursor, (60, 18));
    assert_eq!(p.events.len(), 2);
}

#[test]
fn the_row_set_converts_both_ways() {
    for rows in api::RowSet::ALL {
        assert_eq!(row_set(set(rows)), rows);
    }
}
