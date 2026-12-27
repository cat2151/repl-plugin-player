//! Patterns, Song lanes and placements held in memory (ADR 0062), in the shape of
//! cat-smf-editor's records: u64 ids, one-based Song measures, one `Meter` per measure.
//! The Song is expanded into one clip per placement. The timeline is read as `timeline-view`
//! gives it, and what is written to it is built here as JSON; the app runs the writes.
mod clip;
mod clip_json;
mod panes;
mod playing;
pub mod request;
mod scene;
pub mod sequencer;
mod state;

pub use clip::{from_clip, notes, samples, Note};
pub use clip_json::{clip_events, clip_json, first_note};
pub use panes::{
    error_key, lane_entries, pattern_entries, placement_entries, removable, scene_entries, Edit,
};
pub use playing::{playing, Playing, Sounding};
pub use scene::{Scene, SceneCell};
pub use state::{Audition, Clips, SongClip, State, Written};

use std::fmt;

/// Ticks per quarter note of every clip this app writes.
pub const TICKS_PER_BEAT: u64 = 480;
/// One 4/4 measure. Patterns and the Song are always 4/4.
pub const MEASURE_TICKS: u64 = 4 * TICKS_PER_BEAT;

/// One measure of a pattern, as cat-smf-editor writes it: `numerator / 2^exponent`, `ticks` long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meter {
    pub numerator: u8,
    pub exponent: u8,
    pub ticks: u64,
}

impl Meter {
    pub const FOUR_FOUR: Self = Self {
        numerator: 4,
        exponent: 2,
        ticks: MEASURE_TICKS,
    };
}

/// One clip event as `getClipUmpEvents` returns it: MIDI 1.0 (`0x2…`) or MIDI 2.0 (`0x4…`) UMP.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub tick: u64,
    pub words: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub id: u64,
    /// The track id of the container the pattern sounds on.
    pub container: String,
    pub name: String,
    pub meters: Vec<Meter>,
    /// Sorted by tick. Only a Note Off may sit at [`Pattern::length`]; nothing is past it.
    pub events: Vec<Event>,
}

impl Pattern {
    pub fn length(&self) -> u64 {
        self.meters.iter().map(|m| m.ticks).sum()
    }

    pub fn notes(&self) -> Vec<Note> {
        notes(&self.events, self.length())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lane {
    pub id: u64,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub id: u64,
    pub lane: u64,
    /// One-based Song measure.
    pub measure: u32,
    pub pattern: u64,
    /// Commented out: kept and occupying its cells, but not rendered.
    pub disabled: bool,
}

/// One placement expanded into the clip that sounds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rendered {
    pub placement: u64,
    pub pattern: u64,
    pub track_id: String,
    pub start_tick: u64,
    pub length_ticks: u64,
    pub events: Vec<Event>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    UnknownPattern,
    UnknownLane,
    UnknownPlacement,
    /// Song measures start at 1.
    InvalidMeasure,
    /// Another placement on the same lane covers one of the measures.
    Overlap,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownPattern => "Unknown pattern",
            Self::UnknownLane => "Unknown lane",
            Self::UnknownPlacement => "Unknown placement",
            Self::InvalidMeasure => "Invalid measure",
            Self::Overlap => "Overlaps another placement on the lane",
        })
    }
}

impl std::error::Error for Error {}

/// Every id (pattern, lane, placement, Scene, cell) comes from one counter, so no two records
/// share one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collection {
    pub patterns: Vec<Pattern>,
    pub lanes: Vec<Lane>,
    pub placements: Vec<Placement>,
    pub scenes: Vec<Scene>,
    next_id: u64,
}

impl Collection {
    fn take_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn pattern(&self, id: u64) -> Option<&Pattern> {
        self.patterns.iter().find(|p| p.id == id)
    }

    /// An empty one-measure 4/4 pattern on `container`.
    pub fn create_pattern(&mut self, container: &str) -> u64 {
        let id = self.take_id();
        self.patterns.push(Pattern {
            id,
            container: container.to_owned(),
            name: format!("Pattern {id}"),
            meters: vec![Meter::FOUR_FOUR],
            events: Vec::new(),
        });
        id
    }

    /// Replaces the pattern's events; `false` when they were already the same.
    pub fn set_events(&mut self, pattern: u64, events: Vec<Event>) -> Result<bool, Error> {
        let p = self
            .patterns
            .iter_mut()
            .find(|p| p.id == pattern)
            .ok_or(Error::UnknownPattern)?;
        if p.events == events {
            return Ok(false);
        }
        p.events = events;
        Ok(true)
    }

    pub fn add_lane(&mut self) -> u64 {
        let id = self.take_id();
        let name = (self.lanes.len() + 1).to_string();
        self.lanes.push(Lane { id, name });
        id
    }

    fn measures(&self, pattern: u64) -> Result<u32, Error> {
        let p = self.pattern(pattern).ok_or(Error::UnknownPattern)?;
        Ok(p.meters.len() as u32)
    }

    /// Whether `pattern` fits at `measure` of `lane`, past the placements but `moving`.
    fn check_free(
        &self,
        lane: u64,
        measure: u32,
        pattern: u64,
        moving: Option<u64>,
    ) -> Result<(), Error> {
        if !self.lanes.iter().any(|l| l.id == lane) {
            return Err(Error::UnknownLane);
        }
        if measure == 0 {
            return Err(Error::InvalidMeasure);
        }
        let end = measure
            .checked_add(self.measures(pattern)?)
            .ok_or(Error::InvalidMeasure)?;
        let others = (self.placements.iter()).filter(|p| p.lane == lane && Some(p.id) != moving);
        for other in others {
            let other_end = other.measure + self.measures(other.pattern)?;
            if measure < other_end && end > other.measure {
                return Err(Error::Overlap);
            }
        }
        Ok(())
    }

    /// A placement on the last lane adds an empty lane below it, so the next drop has a free
    /// lane without `+`.
    fn keep_last_lane_empty(&mut self) {
        let last = self.lanes.last().map(|l| l.id);
        if last.is_some_and(|last| self.placements.iter().any(|p| p.lane == last)) {
            self.add_lane();
        }
    }

    pub fn place(&mut self, lane: u64, measure: u32, pattern: u64) -> Result<u64, Error> {
        self.check_free(lane, measure, pattern, None)?;
        let id = self.take_id();
        self.placements.push(Placement {
            id,
            lane,
            measure,
            pattern,
            disabled: false,
        });
        self.keep_last_lane_empty();
        Ok(id)
    }

    pub fn remove(&mut self, placement: u64) -> Result<(), Error> {
        let index = self
            .placements
            .iter()
            .position(|p| p.id == placement)
            .ok_or(Error::UnknownPlacement)?;
        self.placements.remove(index);
        Ok(())
    }

    /// Comments the placement out, or back in.
    pub fn toggle_comment(&mut self, placement: u64) -> Result<(), Error> {
        let p = (self.placements.iter_mut())
            .find(|p| p.id == placement)
            .ok_or(Error::UnknownPlacement)?;
        p.disabled = !p.disabled;
        Ok(())
    }

    /// Moves the placement to start at `measure` of `lane`; it may overlap where it was.
    /// `false` when it was already there.
    pub fn move_placement(
        &mut self,
        placement: u64,
        lane: u64,
        measure: u32,
    ) -> Result<bool, Error> {
        let p = (self.placements.iter())
            .find(|p| p.id == placement)
            .ok_or(Error::UnknownPlacement)?;
        self.check_free(lane, measure, p.pattern, Some(placement))?;
        let p = (self.placements.iter_mut())
            .find(|p| p.id == placement)
            .ok_or(Error::UnknownPlacement)?;
        let moved = (p.lane, p.measure) != (lane, measure);
        (p.lane, p.measure) = (lane, measure);
        self.keep_last_lane_empty();
        Ok(moved)
    }

    /// Deletes the pattern and every placement and Scene cell of it.
    pub fn delete_pattern(&mut self, pattern: u64) -> Result<(), Error> {
        let index = (self.patterns.iter())
            .position(|p| p.id == pattern)
            .ok_or(Error::UnknownPattern)?;
        self.patterns.remove(index);
        self.placements.retain(|p| p.pattern != pattern);
        for scene in &mut self.scenes {
            scene.cells.retain(|c| c.pattern != pattern);
        }
        Ok(())
    }

    /// One clip per placement not commented out, in placement order.
    pub fn render(&self) -> Vec<Rendered> {
        (self.placements.iter())
            .filter(|placement| !placement.disabled)
            .filter_map(|placement| {
                let p = self.pattern(placement.pattern)?;
                Some(Rendered {
                    placement: placement.id,
                    pattern: p.id,
                    track_id: p.container.clone(),
                    start_tick: u64::from(placement.measure - 1) * MEASURE_TICKS,
                    length_ticks: p.length(),
                    events: p.events.clone(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
