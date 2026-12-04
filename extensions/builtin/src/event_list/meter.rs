//! Measures and beats of the timeline, counted in ticks of 480 per quarter note.
use repl_extension_api::clips::Signature;

pub const QUARTER: i64 = 480;

/// A place on the timeline as measure, beat and tick, each from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub measure: i64,
    pub beat: i64,
    pub tick: i64,
}

/// The tick of a timeline position in beats (quarter notes).
pub fn ticks(beat: f64) -> i64 {
    (beat * QUARTER as f64).round() as i64
}

/// The timeline position in beats of `tick`.
pub fn beats(tick: i64) -> f64 {
    tick as f64 / QUARTER as f64
}

/// One time signature from `start` (ticks), and the measures before it.
struct Span {
    start: i64,
    measures: i64,
    beat: i64,
    numerator: i64,
}

impl Span {
    fn measure(&self) -> i64 {
        self.beat * self.numerator
    }
}

pub struct Meter {
    spans: Vec<Span>,
}

impl Meter {
    /// The meter of `signatures`; 4/4 until the first one. A signature that starts
    /// inside a measure ends it there.
    pub fn new(signatures: &[Signature]) -> Self {
        let mut spans = vec![Span {
            start: 0,
            measures: 0,
            beat: QUARTER,
            numerator: 4,
        }];
        for signature in signatures {
            let numerator = i64::from(signature.numerator.max(1));
            let beat = QUARTER * 4 / i64::from(signature.denominator.max(1));
            let start = ticks(signature.start).max(0);
            let last = spans.last().expect("first span");
            let length = last.measure();
            let measures = last.measures + (start - last.start + length - 1) / length;
            if start == last.start {
                spans.pop();
            }
            spans.push(Span {
                start,
                measures,
                beat: beat.max(1),
                numerator,
            });
        }
        Self { spans }
    }

    fn span(&self, tick: i64) -> &Span {
        let index = self.spans.partition_point(|span| span.start <= tick);
        &self.spans[index.saturating_sub(1)]
    }

    /// The tick where `measure` (from 0) starts.
    pub fn measure_start(&self, measure: i64) -> i64 {
        let index = self.spans.partition_point(|span| span.measures <= measure);
        let span = &self.spans[index.saturating_sub(1)];
        span.start + (measure - span.measures).max(0) * span.measure()
    }

    /// The start of the measure `tick` is in.
    pub fn measure_of(&self, tick: i64) -> i64 {
        self.measure_start(self.position(tick).measure)
    }

    /// The ticks of a beat at `tick`.
    pub fn beat_length(&self, tick: i64) -> i64 {
        self.span(tick).beat
    }

    /// The start of the beat `tick` is in.
    pub fn beat_start(&self, tick: i64) -> i64 {
        let span = self.span(tick);
        span.start + (tick - span.start).max(0) / span.beat * span.beat
    }

    /// The start of the beat after the one `tick` is in.
    pub fn next_beat(&self, tick: i64) -> i64 {
        let index = self.spans.partition_point(|span| span.start <= tick);
        let span = &self.spans[index.saturating_sub(1)];
        let next = self.beat_start(tick) + span.beat;
        self.spans
            .get(index)
            .map_or(next, |following| next.min(following.start))
    }

    /// The start of the beat before the one `tick` is in; none in the first beat.
    pub fn previous_beat(&self, tick: i64) -> Option<i64> {
        let start = self.beat_start(tick);
        (start > 0).then(|| self.beat_start(start - 1))
    }

    pub fn position(&self, tick: i64) -> Position {
        let span = self.span(tick);
        let into = (tick - span.start).max(0);
        let rest = into % span.measure();
        Position {
            measure: span.measures + into / span.measure(),
            beat: rest / span.beat,
            tick: rest % span.beat,
        }
    }
}
