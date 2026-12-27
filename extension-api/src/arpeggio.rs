//! C ABI between the Rust arpeggio clock and the UAPMD audio adapter.
use std::ffi::{c_char, c_void};

/// Ticks are 480 per quarter note.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Note {
    pub tick: u32,
    pub length: u32,
    pub pitch: u8,
    /// 1..=127.
    pub velocity: u8,
}

/// One cycle of notes in order of their ticks.
#[repr(C)]
pub struct Phrase {
    pub notes: *const Note,
    pub count: u32,
    pub loop_ticks: u32,
    pub bpm: f64,
}

/// The song's speed from `seconds` on.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TempoPoint {
    pub seconds: f64,
    pub bpm: f64,
}

/// One track's part of an audio block.
#[repr(C)]
pub struct Block {
    pub track: i32,
    pub frames: u32,
    pub rate: f64,
    /// Whether the transport plays.
    pub playing: bool,
    /// The UMP group of the instrument.
    pub group: u8,
    /// The block's frames before the position the transport starts from, where the host
    /// runs the plugins ahead of the start.
    pub preroll: u32,
    /// Where on the timeline the track's clips are read at the block's first frame.
    pub sample: i64,
    /// The loop that ends in this block, as its first sample and the one after its last;
    /// the same value twice without one.
    pub loop_start: i64,
    pub loop_end: i64,
    /// The track's UMP input: `used` of `capacity` words, with delta JR Timestamps.
    pub words: *mut u32,
    pub used: usize,
    pub capacity: usize,
}

/// Where the clock is on the timeline: at `sample` of the track it plays on, it is at `tick`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub sample: i64,
    pub tick: f64,
}

#[repr(C)]
pub struct Api {
    pub version: u32,
    pub note_size: usize,
    pub phrase_size: usize,
    pub tempo_size: usize,
    pub block_size: usize,
    pub place_size: usize,
    pub create: unsafe extern "C" fn() -> *mut c_void,
    pub destroy: unsafe extern "C" fn(*mut c_void),
    /// Plays a phrase on a track; returns null or why it is refused.
    pub set: unsafe extern "C" fn(*mut c_void, i32, *const Phrase) -> *const c_char,
    /// The song's tempos in order of time, which decide the speed and the place of this and
    /// every later phrase. Without any, a phrase plays at its own speed.
    pub set_song: unsafe extern "C" fn(*mut c_void, *const TempoPoint, u32),
    pub clear: unsafe extern "C" fn(*mut c_void),
    /// The track last set, or -1.
    pub track: unsafe extern "C" fn(*mut c_void) -> i32,
    /// A track was added at, or removed from, an index. Requires exclusion of audio callbacks.
    pub tracks_changed: unsafe extern "C" fn(*mut c_void, i32, bool),
    /// Adds the notes of a block to its input. Called for every track of every block.
    pub render: unsafe extern "C" fn(*mut c_void, *mut Block),
    /// Writes where the clock was at the end of the last block that played a phrase; false
    /// before the first.
    pub place: unsafe extern "C" fn(*mut c_void, *mut Place) -> bool,
}
