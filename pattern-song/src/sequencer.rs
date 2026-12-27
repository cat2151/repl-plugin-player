//! The Pattern Sequencer pane's model: a pattern's measures side by side as one grid of
//! 16th-note steps, the pane's state and its actions. A pattern's ticks are its clips' ticks
//! (an audition clip and every Song clip start at the pattern's tick 0), so the same grid
//! edits whichever clip sounds the pattern.
mod cut;
mod pane;
mod view;

pub use cut::{delivered, note_offs};
pub use pane::{apply, Action, Effects, Listen, Pane, Shown};
pub use view::{set, view, View};

use crate::{Event, Pattern, TICKS_PER_BEAT};
use step_sequencer as seq;

/// Every measure of a pattern as one row of steps.
#[derive(Clone, Debug)]
pub struct Sheet {
    /// Step boundaries across the whole pattern, so a note extends across measures.
    pub grid: seq::Grid,
    /// All the steps of all the measures, in order.
    pub measure: seq::Measure,
    /// The first step of each measure.
    pub bars: Vec<usize>,
}

impl Sheet {
    pub fn new(pattern: &Pattern) -> Self {
        let per_beat = TICKS_PER_BEAT as f64;
        let mut start = 0;
        let signatures: Vec<_> = (pattern.meters.iter())
            .map(|meter| {
                let signature = seq::Signature {
                    start: start as f64 / per_beat,
                    numerator: u32::from(meter.numerator),
                    denominator: 1u32 << meter.exponent.min(31),
                };
                start += meter.ticks;
                signature
            })
            .collect();
        let end = pattern.length();
        let grid = seq::Grid::new(
            &signatures,
            seq::Clip {
                start: 0.0,
                ticks_per_beat: per_beat,
                end,
            },
        );
        let mut steps = Vec::new();
        let mut bars = Vec::new();
        for number in 1..=pattern.meters.len() as u32 {
            let Ok(measure) = grid.measure(number) else {
                break;
            };
            bars.push(steps.len());
            steps.extend(measure.steps);
        }
        let measure = seq::Measure {
            number: 1,
            start_beat: 0.0,
            end_beat: end as f64 / per_beat,
            start: 0,
            end,
            steps,
        };
        Self {
            grid,
            measure,
            bars,
        }
    }

    pub fn len(&self) -> usize {
        self.measure.len()
    }

    pub fn is_empty(&self) -> bool {
        self.measure.is_empty()
    }
}

/// A pattern's or a clip's events as the step sequencer's core reads them.
pub fn events(events: &[Event]) -> Vec<seq::Event> {
    (events.iter())
        .map(|e| seq::Event {
            tick: e.tick,
            words: e.words.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests;
