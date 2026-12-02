use std::cell::Cell;

/// A track a pane can follow, by the project's track id.
pub struct Track {
    pub track_id: String,
    pub label: String,
}

/// A note of a MIDI clip, in beats on the timeline.
pub struct Note {
    pub pitch: u8,
    pub start: f64,
    pub end: f64,
}

/// The note's span in one pass through the loop, if its note-on is in the loop.
pub fn note_span(start: f64, end: f64, repeat: Option<(f64, f64)>) -> Option<(f64, f64)> {
    match repeat.filter(|(from, to)| from < to) {
        Some((from, to)) if start < from || start >= to => None,
        Some((_, to)) => Some((start, end.min(to))),
        None => Some((start, end)),
    }
}

pub struct ClipPane<'a> {
    pub tracks: &'a [Track],
    /// The DLL may change the selection to an index in `tracks` or clear it.
    pub selected: &'a Cell<Option<usize>>,
    /// Every note of the selected track's unmuted MIDI clips.
    pub notes: &'a [Note],
    /// The playhead in beats, advanced to the time of this frame while playing.
    pub playhead: f64,
    pub playing: bool,
    /// The loop the playhead repeats, in beats.
    pub repeat: Option<(f64, f64)>,
}

/// The timeline content shown by Note Flow, shared by its pane and port preview.
pub struct NoteFlow<Notes> {
    pub notes: Notes,
    pub playhead: f64,
    pub playing: bool,
    pub repeat: Option<(f64, f64)>,
}

impl<'a> ClipPane<'a> {
    pub fn note_flow(&self) -> NoteFlow<&'a [Note]> {
        NoteFlow {
            notes: self.notes,
            playhead: self.playhead,
            playing: self.playing,
            repeat: self.repeat,
        }
    }
}

/// Note-on counts for a project track's unmuted MIDI clips.
pub struct TrackPitches {
    pub label: String,
    /// Counts by MIDI note number, excluding channel 10.
    pub melodic: [usize; 128],
    /// Counts by pitch class for MIDI channel 10 (a percussion convention).
    pub percussion: [usize; 12],
    /// Pitch classes of melodic MIDI notes held at the playing timeline position.
    pub active_classes: u16,
    /// Lowest melodic MIDI note held at the playing timeline position.
    pub active_lowest: Option<u8>,
}
