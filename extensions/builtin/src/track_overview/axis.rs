//! Where beats, measures and pitches fall in the overview, apart from drawing them.
use repl_extension_api::clips::Signature;

/// Width of one quarter note unzoomed, as cat-smf-editor's piano roll starts.
pub const PX_PER_BEAT: f32 = 96.0;
/// Semitones shown below the lowest and above the highest note of a track.
const MARGIN: u8 = 2;
/// The shortest measure counted, so a signature such as 1/1024 cannot make millions of lines.
const SHORTEST_MEASURE: f64 = 1.0 / 16.0;

/// x of `beat` from the timeline's start, at `scale` px a beat.
pub fn x(beat: f64, scale: f32) -> f32 {
    beat as f32 * scale
}

/// The width of a song that ends at `end`, with one beat after it.
pub fn width(end: f64, scale: f32) -> f32 {
    x(end.max(0.0), scale) + scale
}

/// The beat each measure starts at, from 0 through `end`. Each signature starts a measure,
/// and 4/4 holds before the first one.
pub fn measures(signatures: &[Signature], end: f64) -> Vec<f64> {
    let runs = signatures
        .iter()
        .map(|s| {
            let length = 4.0 * f64::from(s.numerator) / f64::from(s.denominator.max(1));
            (s.start.max(0.0), length.max(SHORTEST_MEASURE))
        })
        .filter(|(start, _)| start.is_finite());
    let mut runs: Vec<(f64, f64)> = runs.collect();
    if runs.first().is_none_or(|(start, _)| *start > 0.0) {
        runs.insert(0, (0.0, 4.0));
    }
    let mut heads = Vec::new();
    for (index, &(start, length)) in runs.iter().enumerate() {
        let next = runs.get(index + 1).map_or(f64::INFINITY, |(next, _)| *next);
        let mut measure = 0.0;
        loop {
            let beat = start + measure * length;
            if beat >= next || beat > end {
                break;
            }
            heads.push(beat);
            measure += 1.0;
        }
    }
    heads
}

/// The start of the measure `beat` is in, of the song that ends at `end` and has measures
/// from `heads`; `None` from the end on.
pub fn measure_at(heads: &[f64], beat: f64, end: f64) -> Option<f64> {
    if !(0.0..end).contains(&beat) {
        return None;
    }
    heads
        .iter()
        .copied()
        .take_while(|head| *head <= beat)
        .last()
}

/// The lowest and highest pitch shown for `pitches`, two semitones past the notes.
pub fn pitch_span(pitches: impl Iterator<Item = u8>) -> Option<(u8, u8)> {
    let (low, high) = pitches.fold(None, |span, pitch| match span {
        None => Some((pitch, pitch)),
        Some((low, high)) => Some((pitch.min(low), pitch.max(high))),
    })?;
    Some((
        low.saturating_sub(MARGIN),
        high.saturating_add(MARGIN).min(127),
    ))
}

/// The top and bottom of `pitch` in a band from `top` and `height` tall that shows `span`,
/// one equal row per semitone with the highest at the top.
pub fn pitch_rows((low, high): (u8, u8), pitch: u8, top: f32, height: f32) -> (f32, f32) {
    let row = height / f32::from(high - low + 1);
    let from = top + f32::from(high.saturating_sub(pitch)) * row;
    (from, from + row)
}
