//! Timeline measures and their 16th-note steps, as ticks of one clip.
use crate::Error;

/// A time signature taking effect at a timeline beat (quarter note).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Signature {
    pub start: f64,
    pub numerator: u32,
    pub denominator: u32,
}

/// Where a clip sits on the timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    /// The timeline beat of the clip's tick 0.
    pub start: f64,
    /// Clip ticks per timeline beat. The app decides it: UAPMD keeps no such value.
    pub ticks_per_beat: f64,
    /// The clip's end tick; no note is placed or extended past it.
    pub end: u64,
}

const STEP_BEATS: f64 = 0.25;
const EPSILON: f64 = 1e-6;

/// One timeline measure, in timeline beats and in clip ticks.
#[derive(Clone, Debug, PartialEq)]
pub struct Measure {
    /// 1 is the first measure of the timeline.
    pub number: u32,
    pub start_beat: f64,
    pub end_beat: f64,
    pub start: u64,
    pub end: u64,
    /// The tick of each step's start; a step ends where the next starts, the last at `end`.
    pub steps: Vec<u64>,
}

impl Measure {
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The ticks `start..end` of `step`.
    pub fn bounds(&self, step: usize) -> (u64, u64) {
        (
            self.steps[step],
            self.steps.get(step + 1).copied().unwrap_or(self.end),
        )
    }

    /// The timeline beat where `step` starts.
    pub fn beat(&self, step: usize) -> f64 {
        self.start_beat + step as f64 * STEP_BEATS
    }

    /// The step sounding at the timeline `beat`, if the beat is in this measure.
    pub fn step_at(&self, beat: f64) -> Option<usize> {
        if beat < self.start_beat - EPSILON || beat >= self.end_beat - EPSILON {
            return None;
        }
        let step = ((beat - self.start_beat) / STEP_BEATS + EPSILON).floor() as usize;
        Some(step.min(self.len().saturating_sub(1)))
    }
}

/// The measures of the timeline over one clip. Step boundaries across the whole clip are
/// kept so that extending and shrinking can cross measures.
#[derive(Clone, Debug)]
pub struct Grid {
    signatures: Vec<Signature>,
    clip: Clip,
    boundaries: Vec<u64>,
}

/// Beats `start..end` and the step count of one measure.
struct Span {
    start: f64,
    end: f64,
    steps: usize,
}

impl Grid {
    /// `signatures` are in timeline order; none means 4/4 throughout.
    pub fn new(signatures: &[Signature], clip: Clip) -> Self {
        let mut signatures: Vec<_> = signatures
            .iter()
            .copied()
            .filter(|s| s.numerator > 0 && s.denominator > 0)
            .collect();
        if signatures.first().is_none_or(|s| s.start > EPSILON) {
            signatures.insert(
                0,
                Signature {
                    start: 0.0,
                    numerator: 4,
                    denominator: 4,
                },
            );
        }
        let mut grid = Self {
            signatures,
            clip,
            boundaries: Vec::new(),
        };
        let end_beat = clip.start + clip.end as f64 / clip.ticks_per_beat.max(EPSILON);
        let mut number = grid.number_at(clip.start);
        let mut boundaries = Vec::new();
        loop {
            let span = grid.span(number);
            for beat in grid.step_beats(&span).chain([span.end]) {
                if let Ok(tick) = u64::try_from(grid.tick(beat)) {
                    boundaries.push(tick);
                }
            }
            if span.end >= end_beat - EPSILON {
                break;
            }
            number += 1;
        }
        boundaries.sort_unstable();
        boundaries.dedup();
        grid.boundaries = boundaries;
        grid
    }

    pub fn clip(&self) -> Clip {
        self.clip
    }

    /// The clip tick at a timeline beat, rounded up to a whole tick like the original grid.
    pub fn tick(&self, beat: f64) -> i64 {
        ((beat - self.clip.start) * self.clip.ticks_per_beat - EPSILON).ceil() as i64
    }

    /// Measure `number` of the timeline, which must lie wholly inside the clip.
    pub fn measure(&self, number: u32) -> Result<Measure, Error> {
        if number == 0 {
            return Err(Error::InvalidMeasure);
        }
        let span = self.span(number);
        let start = u64::try_from(self.tick(span.start));
        let end = u64::try_from(self.tick(span.end));
        let (Ok(start), Ok(end)) = (start, end) else {
            return Err(Error::OutsideClip { measure: number });
        };
        if end > self.clip.end {
            return Err(Error::OutsideClip { measure: number });
        }
        let steps = self
            .step_beats(&span)
            .map(|beat| self.tick(beat) as u64)
            .collect();
        Ok(Measure {
            number,
            start_beat: span.start,
            end_beat: span.end,
            start,
            end,
            steps,
        })
    }

    /// The timeline beat where measure `number` (1 or more) starts, inside the clip or not.
    pub fn start_beat(&self, number: u32) -> f64 {
        self.span(number.max(1)).start
    }

    /// The measure number holding the timeline `beat` (1 for beats before the timeline).
    pub fn number_at(&self, beat: f64) -> u32 {
        let mut first = 1u32;
        for (index, s) in self.signatures.iter().enumerate() {
            let bar = bar_beats(s);
            let next = self.signatures.get(index + 1).map(|n| n.start);
            if next.is_none_or(|n| beat < n - EPSILON) {
                let k = ((beat - s.start) / bar + EPSILON).floor().max(0.0) as u32;
                return first + k;
            }
            first += count(s, next.unwrap());
        }
        first
    }

    /// Whether `tick` is a step boundary.
    pub fn on_grid(&self, tick: u64) -> bool {
        self.boundaries.binary_search(&tick).is_ok()
    }

    /// The first step boundary after `tick`, continuing into the next measure.
    pub fn next(&self, tick: u64) -> Option<u64> {
        let at = self.boundaries.partition_point(|&b| b <= tick);
        self.boundaries.get(at).copied()
    }

    /// The last step boundary before `tick`, continuing into the previous measure.
    pub fn previous(&self, tick: u64) -> Option<u64> {
        let at = self.boundaries.partition_point(|&b| b < tick);
        at.checked_sub(1).map(|i| self.boundaries[i])
    }

    fn span(&self, number: u32) -> Span {
        let mut first = 1u32;
        for (index, s) in self.signatures.iter().enumerate() {
            let bar = bar_beats(s);
            let next = self.signatures.get(index + 1).map(|n| n.start);
            let bars = next.map(|n| count(s, n));
            if bars.is_none_or(|c| number < first + c) {
                let start = s.start + f64::from(number - first) * bar;
                let end = next.map_or(start + bar, |n| (start + bar).min(n));
                let steps = (s.numerator * 16).div_ceil(s.denominator) as usize;
                return Span { start, end, steps };
            }
            first += bars.unwrap();
        }
        unreachable!("the last signature runs forever")
    }

    fn step_beats<'a>(&self, span: &'a Span) -> impl Iterator<Item = f64> + 'a {
        (0..span.steps)
            .map(|step| span.start + step as f64 * STEP_BEATS)
            .take_while(|&beat| beat < span.end - EPSILON)
    }
}

fn bar_beats(s: &Signature) -> f64 {
    f64::from(s.numerator) * 4.0 / f64::from(s.denominator)
}

/// Measures from `s` up to the next signature at `next`; the last may be cut short.
fn count(s: &Signature, next: f64) -> u32 {
    ((next - s.start) / bar_beats(s) - EPSILON).ceil().max(0.0) as u32
}
