//! Every project track's clips, for extensions that read the whole project.
use crate::clips::Signature;
use std::cell::Cell;
use std::path::PathBuf;
use std::time::Instant;

/// The clips of every project track, with the transport they are heard at.
pub struct Tracks<'a> {
    /// Every track in project order, also tracks without clips.
    pub tracks: &'a [Track],
    /// The time signatures in timeline order; the first starts at beat 0.
    pub signatures: &'a [Signature],
    /// The beat the last clip or the loop ends at, at least 4.
    pub end: f64,
    /// The playhead in beats, advanced to the time of this frame while playing.
    pub playhead: f64,
    pub playing: bool,
    /// The loop the playhead repeats, in beats.
    pub repeat: Option<(f64, f64)>,
    /// Beats per minute at the playhead.
    pub tempo: f64,
    /// When the app read the transport.
    pub read_at: Instant,
    /// The playhead in beats when the app read the transport, not advanced.
    pub read_playhead: f64,
    /// The pane adds what was clicked this frame; the app decides what a click does.
    pub clicks: &'a Cell<Vec<Click>>,
}

/// Where a pane of the tracks was clicked, in beats on the timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    /// The measure that starts at `beat`, on the row of `track`, an index in [`Tracks::tracks`].
    Measure { track: usize, beat: f64 },
    /// The minimap, at `beat`.
    Minimap { beat: f64 },
}

pub struct Track {
    /// The track's id in the project; empty when it has none.
    pub id: String,
    pub label: String,
    /// The names of the track's plugins on one line; empty when it has none.
    pub plugins: String,
    /// The track's place among the tracks that are not only audio, as the clip panes and the
    /// Song list them; `None` for a track of audio clips only.
    pub place: Option<usize>,
    /// Whether the track is heard in the mix.
    pub admitted_to_mix: bool,
    /// The track's clips in timeline order, also the muted ones.
    pub clips: Vec<Clip>,
}

pub struct Clip {
    /// In beats on the timeline.
    pub start: f64,
    pub end: f64,
    pub muted: bool,
    /// The name of the pattern a Pattern Song clip sounds; empty for any other clip.
    pub name: String,
    /// The notes of a MIDI clip; empty for an audio clip.
    pub notes: Vec<Note>,
    /// The file of an audio clip; `None` for a MIDI clip.
    pub audio: Option<Audio>,
}

pub struct Audio {
    pub path: PathBuf,
    /// The second of the file heard at [`Tracks::read_playhead`], held at the clip's
    /// first or last second outside the clip.
    pub read_seconds: f64,
}

/// A note of a MIDI clip, in beats on the timeline.
pub struct Note {
    pub pitch: u8,
    /// The MIDI channel from 0, so channel 10 is 9.
    pub channel: u8,
    pub start: f64,
    pub end: f64,
}
