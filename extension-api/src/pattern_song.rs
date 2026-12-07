//! What the app gives the Pattern list and Song panes each frame, and what they ask for.
//! The app holds the patterns and the Song and writes the timeline; the panes draw them and
//! turn clicks and drops into [`Action`]s.
use crate::clips::Track;
use eframe::egui;
use std::cell::Cell;

/// One pattern as the panes list it.
pub struct PatternEntry {
    pub id: u64,
    /// The track the pattern sounds on.
    pub track_id: String,
    pub name: String,
    pub measures: u32,
    pub notes: Vec<PatternNote>,
    /// How far the playhead is through the pattern, 0 to 1, while it sounds.
    pub playing: Option<f32>,
}

/// One note of a pattern, in measures from the pattern's start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatternNote {
    pub pitch: u8,
    pub start: f32,
    pub end: f32,
}

/// One Scene as the Pattern list lists it.
pub struct SceneEntry {
    pub id: u64,
    pub name: String,
    pub measures: u32,
    /// How far the playhead is through the Scene, 0 to 1, while it sounds.
    pub playing: Option<f32>,
}

/// One Song row; placements on different lanes may sound at once.
pub struct LaneEntry {
    pub id: u64,
    pub name: String,
}

/// One pattern placed on a lane.
pub struct PlacementEntry {
    pub id: u64,
    pub lane: u64,
    /// The placed pattern.
    pub pattern: u64,
    /// One-based Song measure where it starts.
    pub measure: u32,
    /// How many measures it covers.
    pub measures: u32,
    /// Commented out: drawn faint and not played.
    pub disabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// A pattern holding one C4 on the track, auditioned at once as [`Action::Audition`]
    /// does.
    Create {
        track_id: String,
    },
    /// Loop the pattern alone on its track, and show it in every open step sequencer.
    Audition(u64),
    /// Loop the Scene alone from its start, in place of the audition and the Song.
    AuditionScene(u64),
    /// Place the pattern on the lane at the one-based measure, unless it overlaps.
    Place {
        pattern: u64,
        lane: u64,
        measure: u32,
    },
    /// Take the placement out of the Song.
    Remove(u64),
    /// Comment the placement out so it does not play, or back in.
    ToggleComment(u64),
    /// Move the placement to start at the one-based measure of the lane, unless it overlaps
    /// another placement there.
    Move {
        placement: u64,
        lane: u64,
        measure: u32,
    },
    /// Delete the pattern and every placement of it.
    DeletePattern(u64),
    AddLane,
    /// A new track at the end holding the kind's instrument, for patterns to sound on.
    CreateContainer(ContainerKind),
    /// Remove the track, one of [`PatternSongPane::removable`], and its instrument.
    RemoveContainer {
        track_id: String,
    },
    /// Write the Song to the timeline and play it from the one-based measure.
    PlaySong {
        measure: u32,
        /// The pattern every open Event List then shows: its track, at `measure`.
        show: Option<u64>,
    },
    /// Stop the Song playing; its clips stay on the timeline for the next [`Action::PlaySong`].
    StopSong,
    /// Repeat the one-based measures `a` to `b`, both included, and play the Song from `a`.
    SetRepeat {
        a: u32,
        b: u32,
    },
    /// Repeat the whole Song again, playing on where it is.
    ClearRepeat,
    /// Give the open Pattern list pane focus.
    FocusPatternList,
    /// Give the open Song pane focus, where its cursor is.
    FocusSong,
}

/// What a new container sounds like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    /// Surge XT's Init Saw.
    InitSaw,
    /// A sforzando drum kit.
    DrumKit,
}

pub struct PatternSongPane<'a> {
    pub tracks: &'a [Track],
    /// The tracks whose rows offer removal: the empty containers, which hold no pattern and
    /// no clip, while another row is left.
    pub removable: &'a [String],
    /// In the order they were made.
    pub patterns: &'a [PatternEntry],
    /// The pattern looping now.
    pub auditioning: Option<u64>,
    /// In the order they were made.
    pub scenes: &'a [SceneEntry],
    /// The Scene looping now.
    pub auditioning_scene: Option<u64>,
    /// Top to bottom.
    pub lanes: &'a [LaneEntry],
    pub placements: &'a [PlacementEntry],
    /// Where the playhead is while the Song plays, in measures from the Song's start: 0.5 is
    /// the middle of measure 1. `None` while nothing plays and while a pattern is auditioned.
    pub playing_at: Option<f32>,
    /// The one-based measures repeated, both included: [`Action::SetRepeat`]'s.
    pub repeat: Option<(u32, u32)>,
    /// The DLL adds its actions of this frame.
    pub actions: &'a Cell<Vec<Action>>,
    /// The id the pane's focus is on.
    pub focus: egui::Id,
    /// The actions of the pane's keys of `keybinds.toml` pressed this frame while it had
    /// focus, by name, in the order pressed.
    pub keys: &'a [&'a str],
    /// Why the Song's last place, move or removal failed, translated, until one succeeds.
    pub error: Option<&'a str>,
}
