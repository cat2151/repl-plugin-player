//! Expectations follow cat-smf-editor's `score::step_notes` and melody grid tests; the S
//! numbers are the rows of the step sequencer spec table.
use super::*;

mod edit;
mod layout;
mod time;

const C4: u8 = 60;
const STEP: u64 = 120;
const BAR: u64 = 1920;

/// A 4/4 timeline and a four-measure clip from beat 0, 480 ticks per beat.
fn grid() -> Grid {
    grid_with(&[], 0.0, 480.0, 4 * BAR)
}

fn grid_with(signatures: &[(f64, u32, u32)], start: f64, ticks_per_beat: f64, end: u64) -> Grid {
    let signatures: Vec<_> = signatures
        .iter()
        .map(|&(start, numerator, denominator)| Signature {
            start,
            numerator,
            denominator,
        })
        .collect();
    Grid::new(
        &signatures,
        Clip {
            start,
            ticks_per_beat,
            end,
        },
    )
}

fn midi2(tick: u64, on: bool, pitch: u8) -> Event {
    Event {
        tick,
        words: ump::words(on, 0, 0, pitch),
    }
}

fn midi1(tick: u64, status: u8, pitch: u8, velocity: u8) -> Event {
    Event {
        tick,
        words: vec![
            0x2000_0000 | u32::from(status) << 16 | u32::from(pitch) << 8 | u32::from(velocity),
        ],
    }
}

/// Notes as MIDI 2.0 events in timeline order, as `addUmpEvent` would leave them.
fn clip(notes: &[(u8, u64, u64)]) -> Vec<Event> {
    let mut events = Vec::new();
    for &(pitch, start, end) in notes {
        for event in [midi2(start, true, pitch), midi2(end, false, pitch)] {
            let at = events.partition_point(|e: &Event| e.tick <= event.tick);
            events.insert(at, event);
        }
    }
    events
}

/// (start, end) of every note of `pitch`.
fn spans(events: &[Event], pitch: u8) -> Vec<(u64, u64)> {
    notes(events)
        .into_iter()
        .filter(|n| n.pitch == pitch)
        .map(|n| (n.start, n.end))
        .collect()
}

fn row(grid: &Grid, events: &[Event], number: u32, pitch: u8) -> Vec<Cell> {
    cells(grid, &notes(events), &grid.measure(number).unwrap(), pitch)
}

const EMPTY: Cell = Cell::Empty;
const HEAD: Cell = Cell::Head { aligned: true };
const CONT: Cell = Cell::Continuation { aligned: true };
