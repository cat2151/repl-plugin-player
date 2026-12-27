//! The realtime arpeggio (`repl.arpeggio`) as a clip on its track: its notes around the
//! playhead, on the timeline's beats. The project holds no clip of it, and the notes move
//! with the playhead, so they are placed again at every refresh.
use crate::clock::Clock;
use crate::projection::{array, number, Clip, Note, View};
use serde_json::Value;

const TICKS_PER_BEAT: f64 = 480.0;
/// Beats placed on each side of the playhead beyond one cycle of the notes: more than a
/// pane shows, and than the playhead moves until the next read.
const MARGIN: f64 = 8.0;

/// Where the arpeggio is on the timeline.
enum Anchor {
    /// With a song, the song's beats are the arpeggio's ticks.
    Song,
    /// Without one, the clock was at `tick` at `seconds` and goes at `per_second`.
    Free {
        seconds: f64,
        tick: f64,
        per_second: f64,
    },
}

impl Anchor {
    fn of(arpeggio: &Value, rate: f64) -> Option<Self> {
        if arpeggio["songEnd"].is_number() {
            return Some(Self::Song);
        }
        let place = &arpeggio["place"];
        let bpm = number(&arpeggio["bpm"], 0.0);
        (bpm > 0.0).then_some(())?;
        Some(Self::Free {
            seconds: place["sample"].as_f64()? / rate,
            tick: place["tick"].as_f64()?,
            per_second: bpm / 60.0 * TICKS_PER_BEAT,
        })
    }

    fn beat(&self, clock: &Clock, tick: f64) -> f64 {
        match *self {
            Self::Song => tick / TICKS_PER_BEAT,
            Self::Free {
                seconds,
                tick: at,
                per_second,
            } => clock.beat(seconds + (tick - at) / per_second),
        }
    }

    fn tick(&self, clock: &Clock, beat: f64) -> f64 {
        match *self {
            Self::Song => beat * TICKS_PER_BEAT,
            Self::Free {
                seconds,
                tick,
                per_second,
            } => tick + (clock.seconds(beat) - seconds) * per_second,
        }
    }
}

/// The beat ranges to place notes in: within `span` of `playhead`, and with a song's loop
/// `repeat`, inside the loop where the playhead comes round to.
fn ranges(playhead: f64, span: f64, repeat: Option<(f64, f64)>) -> Vec<(f64, f64)> {
    let Some((start, end)) = repeat.filter(|(start, end)| end > start) else {
        return vec![((playhead - span).max(0.0), playhead + span)];
    };
    let length = end - start;
    if length <= 2.0 * span {
        return vec![(start, end)];
    }
    [-length, 0.0, length]
        .into_iter()
        .map(|shift| {
            let from = (playhead - span + shift).max(start);
            (from, (playhead + span + shift).min(end))
        })
        .filter(|(from, to)| from < to)
        .collect()
}

/// The arpeggio's notes as a clip when it plays on `track` (a snapshot track).
pub(crate) fn clip(
    arpeggio: &Value,
    track: &Value,
    clock: &Clock,
    rate: f64,
    playhead: f64,
    repeat: Option<(f64, f64)>,
) -> Option<Clip> {
    let index = arpeggio["track"].as_f64()?;
    (Some(index) == track["trackIndex"].as_f64()).then_some(())?;
    let cycle = number(&arpeggio["loopTicks"], 0.0);
    (cycle > 0.0).then_some(())?;
    let anchor = Anchor::of(arpeggio, rate)?;
    let phrase: Vec<(f64, f64, u8)> = array(&arpeggio["notes"])
        .iter()
        .filter_map(|note| {
            let pitch = note["pitch"].as_u64().filter(|pitch| *pitch < 128)? as u8;
            Some((note["tick"].as_f64()?, note["length"].as_f64()?, pitch))
        })
        .collect();
    let song = matches!(anchor, Anchor::Song);
    let ranges = ranges(
        playhead,
        MARGIN + cycle / TICKS_PER_BEAT,
        repeat.filter(|_| song),
    );
    let mut notes = Vec::new();
    for &(from, to) in &ranges {
        let (first, last) = (anchor.tick(clock, from), anchor.tick(clock, to));
        let mut turn = (first.max(0.0) / cycle).floor();
        while turn * cycle < last {
            for &(tick, length, pitch) in &phrase {
                let tick = turn * cycle + tick;
                if tick < 0.0 || tick + length <= first || tick >= last {
                    continue;
                }
                let start = anchor.beat(clock, tick).max(from);
                let end = anchor.beat(clock, tick + length).min(to);
                if start < end {
                    notes.push(Note {
                        pitch,
                        group: 0,
                        channel: 0,
                        start,
                        end,
                        open: false,
                    });
                }
            }
            turn += 1.0;
        }
    }
    Some(Clip {
        label: String::new(),
        start: ranges.first()?.0,
        end: ranges.last()?.1,
        muted: false,
        audio: None,
        events: Vec::new(),
        stored: None,
        notes,
    })
}

/// Places the notes of the arpeggio in `snapshot` again around `view`'s playhead, where
/// `view` was built with them.
pub(crate) fn refresh(view: &mut View, snapshot: &Value, rate: f64) {
    let Some(index) = view.arpeggio else {
        return;
    };
    let Some(track) = array(&snapshot["tracks"]).get(index) else {
        return;
    };
    let repeat = view.loop_start.zip(view.loop_end);
    let clip = clip(
        &snapshot["arpeggio"],
        track,
        &view.clock,
        rate,
        view.playhead,
        repeat,
    );
    let clips = &mut view.tracks[index].clips;
    clips.pop();
    match clip {
        Some(clip) => {
            view.end = view.end.max(clip.end);
            clips.push(clip);
        }
        None => view.arpeggio = None,
    }
}

#[cfg(test)]
#[path = "arpeggio_clip_tests.rs"]
mod tests;
