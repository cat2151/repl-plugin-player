//! The rows of an event list: the events of a track's unmuted MIDI clips by beat.
use crate::timeline::projection::{Clip, Event as ClipEvent, View};
use repl_extension_api::clips::Event;
use std::collections::HashMap;

/// Each row's event and its clip, by beat; one beat keeps clip order.
pub(super) fn rows<'a>(view: &'a View, track_id: &str) -> Vec<(&'a Clip, &'a ClipEvent)> {
    let track = view.tracks.iter().find(|track| track.id == track_id);
    let clips = track.into_iter().flat_map(|track| &track.clips);
    let mut rows: Vec<_> = clips
        .filter(|clip| !clip.muted && clip.audio.is_none())
        .flat_map(|clip| clip.events.iter().map(move |event| (clip, event)))
        .collect();
    rows.sort_by(|a, b| a.1.beat.total_cmp(&b.1.beat));
    rows
}

/// The rows as the pane is given them, each note-on with the row of its note-off.
pub(super) fn events(view: &View, track_id: &str) -> Vec<Event> {
    let rows = rows(view, track_id);
    let key = |clip: &Clip, index: usize| (clip as *const Clip, index);
    let row_of: HashMap<_, _> = (rows.iter().enumerate())
        .map(|(row, (clip, event))| (key(clip, event.index), row))
        .collect();
    rows.iter()
        .map(|(clip, event)| Event {
            beat: event.beat,
            tick: event.tick,
            words: event.words.clone(),
            length: event.length,
            off: (event.off).and_then(|off| row_of.get(&key(clip, off)).copied()),
        })
        .collect()
}
