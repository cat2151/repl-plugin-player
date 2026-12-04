//! What the rows show of the track's note-ons as a whole, as cat-smf-editor's note view.
use super::cells::note_on;
use super::meter::ticks;
use repl_extension_api::clips::Event;

pub struct Notes {
    /// The first note-on, when every note-on has its velocity.
    pub uniform_velocity: Option<usize>,
    /// Per event: a note-on still sounding at the next later note-on.
    pub overlaps: Vec<bool>,
    /// The lowest and highest key of the note-ons.
    pub range: Option<(u8, u8)>,
}

impl Notes {
    pub fn new(events: &[Event]) -> Self {
        let ons: Vec<(usize, u8, u8)> = (events.iter().enumerate())
            .filter_map(|(index, event)| {
                note_on(&event.words).map(|(key, velocity)| (index, key, velocity))
            })
            .collect();
        let uniform_velocity = ons.first().and_then(|&(head, _, velocity)| {
            (ons.iter().all(|&(_, _, other)| other == velocity)).then_some(head)
        });
        let range = ons.iter().fold(None, |range, &(_, key, _)| {
            Some(range.map_or((key, key), |(low, high): (u8, u8)| {
                (low.min(key), high.max(key))
            }))
        });
        let mut overlaps = vec![false; events.len()];
        let mut current = None;
        let mut following = None;
        for &(index, _, _) in ons.iter().rev() {
            let event = &events[index];
            let tick = ticks(event.beat);
            if current != Some(tick) {
                following = current;
                current = Some(tick);
            }
            overlaps[index] = following
                .zip(event.length)
                .is_some_and(|(next, length)| tick + ticks(length) > next);
        }
        Self {
            uniform_velocity,
            overlaps,
            range,
        }
    }
}
