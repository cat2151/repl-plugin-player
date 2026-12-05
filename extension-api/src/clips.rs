use eframe::egui;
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

/// An event of a MIDI clip, at its place on the timeline.
pub struct Event {
    /// The position on the timeline, in beats.
    pub beat: f64,
    /// The position in the clip, in the clip's ticks; `None` when the app could not
    /// pair the event with the clip's stored events.
    pub tick: Option<u64>,
    /// The UMP words.
    pub words: Vec<u32>,
    /// For a note-on, the beats until its note-off or the clip's end.
    pub length: Option<f64>,
    /// For a note-on, the row of its note-off.
    pub off: Option<usize>,
}

/// A time signature that holds from `start` (beats) to the next one.
pub struct Signature {
    pub start: f64,
    pub numerator: u32,
    pub denominator: u32,
}

/// The note's span in one pass through the loop, if its note-on is in the loop.
pub fn note_span(start: f64, end: f64, repeat: Option<(f64, f64)>) -> Option<(f64, f64)> {
    match repeat.filter(|(from, to)| from < to) {
        Some((from, to)) if start < from || start >= to => None,
        Some((_, to)) => Some((start, end.min(to))),
        None => Some((start, end)),
    }
}

/// A note-on to sound: its UMP group and channel, key, and velocity in 7 bits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteOn {
    pub group: u8,
    pub channel: u8,
    pub key: u8,
    pub velocity: u8,
}

/// What a pane asks the app to do; the app takes them after drawing the pane. Positions are
/// in beats on the timeline.
#[derive(Debug, PartialEq)]
pub enum Request {
    /// Sound `notes` on the shown track's instrument, as notes at `start` lasting `length`,
    /// in place of the notes sounded before; with no notes, only those stop.
    Audition {
        notes: Vec<NoteOn>,
        start: f64,
        length: f64,
    },
    /// Play the project from `beat`, also while it plays; with `end`, stop there.
    Play {
        beat: f64,
        end: Option<f64>,
    },
    Stop,
    /// Repeat playback from `start` to `end`.
    Repeat {
        start: f64,
        end: f64,
    },
    ClearRepeat,
    /// Change the shown track's events as one undoable step.
    Edit(Vec<Change>),
    /// Undo the project's last step.
    Undo,
}

/// A change to the events of [`ClipPane::events`], by row.
#[derive(Debug, PartialEq)]
pub enum Change {
    Remove(usize),
    /// Replace the row's event with `words` at `beat`, in the same clip.
    Set {
        row: usize,
        beat: f64,
        words: Vec<u32>,
    },
    /// Add `words` at `beat` to the clip of the row.
    Insert {
        row: usize,
        beat: f64,
        words: Vec<u32>,
    },
}

pub struct ClipPane<'a> {
    pub tracks: &'a [Track],
    /// The DLL may change the selection to an index in `tracks` or clear it.
    pub selected: &'a Cell<Option<usize>>,
    /// Every note of the selected track's unmuted MIDI clips.
    pub notes: &'a [Note],
    /// Every event of the selected track's unmuted MIDI clips, in timeline order.
    pub events: &'a [Event],
    /// The project's time signatures in order; the first starts at beat 0.
    pub signatures: &'a [Signature],
    /// The playhead in beats, advanced to the time of this frame while playing.
    pub playhead: f64,
    pub playing: bool,
    /// The loop the playhead repeats, in beats.
    pub repeat: Option<(f64, f64)>,
    /// The DLL adds its requests of this frame.
    pub requests: &'a Cell<Vec<Request>>,
    /// The id the pane's focus is on.
    pub focus: egui::Id,
    /// The actions of the pane's keys of `keybinds.toml` pressed this frame while it had
    /// focus, by name, in the order pressed.
    pub keys: &'a [&'a str],
    /// A beat the Event List puts its cursor on this frame, on the first row there, and
    /// scrolls to, without stopping playback or the following of the playhead.
    pub reveal: Option<f64>,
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
