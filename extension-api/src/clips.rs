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
