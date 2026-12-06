use repl_extension_api::{clips::note_span, tracks::Tracks};

/// MIDI channel 10, read as percussion by convention.
const PERCUSSION_CHANNEL: u8 = 9;

/// Note-on counts for a project track's unmuted MIDI clips.
pub(super) struct TrackPitches<'a> {
    pub label: &'a str,
    /// Counts by MIDI note number, excluding channel 10.
    pub melodic: [usize; 128],
    /// Counts by pitch class for MIDI channel 10.
    pub percussion: [usize; 12],
    /// Pitch classes of melodic MIDI notes held at the playing timeline position.
    pub active_classes: u16,
    /// Lowest melodic MIDI note held at the playing timeline position.
    pub active_lowest: Option<u8>,
}

pub(super) fn count<'a>(notes: &Tracks<'a>) -> Vec<TrackPitches<'a>> {
    let now = notes.playing.then_some(notes.playhead);
    notes
        .tracks
        .iter()
        .map(|track| {
            let mut pitches = TrackPitches {
                label: &track.label,
                melodic: [0; 128],
                percussion: [0; 12],
                active_classes: 0,
                active_lowest: None,
            };
            let unmuted = (track.clips.iter()).filter(|clip| !clip.muted && clip.audio.is_none());
            for note in unmuted.flat_map(|clip| &clip.notes) {
                if note.channel == PERCUSSION_CHANNEL {
                    pitches.percussion[usize::from(note.pitch % 12)] += 1;
                    continue;
                }
                pitches.melodic[usize::from(note.pitch)] += 1;
                let sounding = now.is_some_and(|now| {
                    note_span(note.start, note.end, notes.repeat)
                        .is_some_and(|(on, off)| on <= now && now < off)
                });
                if sounding {
                    pitches.active_classes |= 1 << (note.pitch % 12);
                    pitches.active_lowest =
                        Some((pitches.active_lowest).map_or(note.pitch, |low| low.min(note.pitch)));
                }
            }
            pitches
        })
        .collect()
}
