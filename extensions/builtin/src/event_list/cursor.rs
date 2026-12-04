//! The cursor of the list: on a row, or between rows at a measure or beat with no event.
use super::meter::Meter;
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Row(usize),
    /// A timeline tick with no row, shown before the first row after it.
    Gap(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Rows(isize),
    First,
    Last,
    /// To the start of the next (`true`) or previous measure.
    Measure(bool),
    /// To the start of the next (`true`) or previous beat.
    Beat(bool),
}

/// Where `step` takes `cursor` over rows at timeline `ticks` (ascending). Moves stop at
/// the ends; no cursor yet starts from the first row.
pub fn apply(cursor: Option<Cursor>, step: Move, ticks: &[i64], meter: &Meter) -> Option<Cursor> {
    let last = ticks.len().checked_sub(1)?;
    let row = |index: usize| Some(Cursor::Row(index.min(last)));
    match step {
        Move::First => row(0),
        Move::Last => row(last),
        Move::Rows(rows) => match cursor {
            None => row(0),
            Some(Cursor::Row(index)) => row(index.min(last).saturating_add_signed(rows)),
            Some(Cursor::Gap(tick)) => {
                let after = ticks.partition_point(|&at| at < tick);
                match rows > 0 {
                    true => row(after + rows.unsigned_abs() - 1),
                    false => row(after.saturating_sub(rows.unsigned_abs())),
                }
            }
        },
        Move::Measure(forward) | Move::Beat(forward) => {
            let at = match cursor {
                None => ticks[0],
                Some(Cursor::Row(index)) => ticks[index.min(last)],
                Some(Cursor::Gap(tick)) => tick,
            };
            let target = match step {
                Move::Measure(_) => {
                    let measure = meter.position(at).measure;
                    let measure = if forward { measure + 1 } else { measure - 1 };
                    meter.measure_start(measure.max(0))
                }
                _ if forward => meter.next_beat(at),
                _ => match meter.previous_beat(at) {
                    Some(tick) => tick,
                    None => return cursor,
                },
            };
            // Not past the beat of the last event, as cat-smf-editor stops.
            if target > meter.beat_start(ticks[last]) {
                return cursor;
            }
            let index = ticks.partition_point(|&tick| tick < target);
            match ticks.get(index) == Some(&target) {
                true => row(index),
                false => Some(Cursor::Gap(target)),
            }
        }
    }
}

/// The timeline tick of `cursor` over rows at `ticks`.
pub fn tick(cursor: Cursor, ticks: &[i64]) -> Option<i64> {
    match cursor {
        Cursor::Row(index) => ticks.get(index).copied(),
        Cursor::Gap(tick) => Some(tick),
    }
}

/// The rows from the row `anchor` to the cursor; with the cursor between rows, the rows
/// between the anchor and it.
pub fn selection(
    anchor: Option<usize>,
    cursor: Option<Cursor>,
    ticks: &[i64],
) -> Option<RangeInclusive<usize>> {
    let anchor = anchor?.min(ticks.len().checked_sub(1)?);
    Some(match cursor? {
        Cursor::Row(index) => anchor.min(index)..=anchor.max(index),
        Cursor::Gap(tick) => match ticks.partition_point(|&at| at < tick) {
            after if after > anchor => anchor..=after - 1,
            after => after..=anchor,
        },
    })
}
