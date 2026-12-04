//! Edits of the clip's notes, returned as UMP events to remove and add. Each note keeps its
//! own Note Off; events other than notes are never touched.
use crate::{
    time::{Grid, Measure},
    ump::{self, Event, Note},
    Error,
};

/// Removing `remove` (indices into the edited events, highest first) and then appending
/// `add` in order, each after every event already at its tick, as `addUmpEvent` does,
/// gives the edited clip.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub remove: Vec<usize>,
    pub add: Vec<Event>,
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        self.remove.is_empty() && self.add.is_empty()
    }

    /// The events after the edit, for showing a drag before it is committed.
    pub fn apply(&self, events: &[Event]) -> Vec<Event> {
        let mut out = events.to_vec();
        for &index in &self.remove {
            out.remove(index);
        }
        for event in &self.add {
            let at = out.partition_point(|e| e.tick <= event.tick);
            out.insert(at, event.clone());
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    Longer,
    Shorter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggled {
    Placed,
    Removed,
}

/// The edited events, each remembering its index in the original events.
#[derive(Clone)]
struct Draft {
    items: Vec<(Option<usize>, Event)>,
}

impl Draft {
    fn new(events: &[Event]) -> Self {
        Self {
            items: events
                .iter()
                .cloned()
                .enumerate()
                .map(|(i, e)| (Some(i), e))
                .collect(),
        }
    }

    fn events(&self) -> Vec<Event> {
        self.items.iter().map(|(_, e)| e.clone()).collect()
    }

    fn notes(&self) -> Vec<Note> {
        ump::notes(&self.events())
    }

    fn remove(&mut self, mut indices: Vec<usize>) {
        indices.sort_unstable();
        indices.dedup();
        for index in indices.into_iter().rev() {
            self.items.remove(index);
        }
    }

    /// A Note On goes after everything at its tick; a Note Off goes before a Note On of the
    /// same group, channel and pitch at its tick, so a note ending where the next begins
    /// does not cut it.
    fn place(&mut self, event: Event) {
        let voice = ump::voice(&event.words);
        let at = if voice.is_some_and(|v| v.on) {
            self.items.partition_point(|(_, e)| e.tick <= event.tick)
        } else {
            self.items
                .iter()
                .position(|(_, e)| {
                    e.tick > event.tick
                        || (e.tick == event.tick && same_on(ump::voice(&e.words), voice))
                })
                .unwrap_or(self.items.len())
        };
        self.items.insert(at, (None, event));
    }

    /// Kept events stay where they are; an added event appended after a kept event of the same
    /// voice at the same tick would land behind it, so such kept events are re-added.
    fn finish(self, original: usize) -> Edit {
        let mut kept = vec![false; original];
        let mut add = Vec::new();
        let mut group_tick = None;
        let mut added_voices: Vec<(u8, u8, u8)> = Vec::new();
        for (origin, event) in self.items {
            if group_tick != Some(event.tick) {
                group_tick = Some(event.tick);
                added_voices.clear();
            }
            let voice = ump::voice(&event.words).map(|v| (v.group, v.channel, v.pitch));
            let behind = voice.is_some_and(|v| added_voices.contains(&v));
            match origin {
                Some(index) if !behind => kept[index] = true,
                _ => {
                    added_voices.extend(voice);
                    add.push(event);
                }
            }
        }
        Edit {
            remove: (0..original).rev().filter(|&i| !kept[i]).collect(),
            add,
        }
    }
}

fn same_on(a: Option<ump::Voice>, b: Option<ump::Voice>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            a.on && (a.group, a.channel, a.pitch) == (b.group, b.channel, b.pitch)
        }
        _ => false,
    }
}

fn check(measure: &Measure, pitch: u8, step: usize) -> Result<(), Error> {
    if pitch > 127 {
        return Err(Error::InvalidPitch);
    }
    if step >= measure.len() {
        return Err(Error::InvalidStep);
    }
    Ok(())
}

/// Removes every note of `pitch` covering the step, or places a one-step note there with the
/// group and channel of the clip's first note (0 without notes).
pub fn toggle(
    events: &[Event],
    measure: &Measure,
    pitch: u8,
    step: usize,
) -> Result<(Edit, Toggled), Error> {
    check(measure, pitch, step)?;
    let mut draft = Draft::new(events);
    let toggled = toggle_in(&mut draft, measure, pitch, step);
    Ok((draft.finish(events.len()), toggled))
}

fn toggle_in(draft: &mut Draft, measure: &Measure, pitch: u8, step: usize) -> Toggled {
    let (start, end) = measure.bounds(step);
    let covering: Vec<usize> = draft
        .notes()
        .into_iter()
        .filter(|n| n.pitch == pitch && n.covers(start, end))
        .flat_map(|n| [n.on, n.off])
        .collect();
    if !covering.is_empty() {
        draft.remove(covering);
        return Toggled::Removed;
    }
    let (group, channel) = draft
        .items
        .iter()
        .find_map(|(_, e)| ump::voice(&e.words).filter(|v| v.on))
        .map_or((0, 0), |v| (v.group, v.channel));
    draft.place(Event {
        tick: start,
        words: ump::words(true, group, channel, pitch),
    });
    draft.place(Event {
        tick: end,
        words: ump::words(false, group, channel, pitch),
    });
    Toggled::Placed
}

/// Moves the end of the note covering the step by one step boundary. Stops without error at
/// the next head of the same pitch, at the clip end and at one step. An end off the grid
/// lands on the nearest boundary in that direction; the start never moves.
pub fn resize(
    grid: &Grid,
    events: &[Event],
    measure: &Measure,
    pitch: u8,
    step: usize,
    length: Length,
) -> Result<Edit, Error> {
    check(measure, pitch, step)?;
    let (start, end) = measure.bounds(step);
    let mut draft = Draft::new(events);
    resize_in(
        &mut draft,
        grid,
        |n| n.pitch == pitch && n.covers(start, end),
        length,
    )?;
    Ok(draft.finish(events.len()))
}

/// Resizes the first note (by pitch, then start) that `pick` accepts.
fn resize_in(
    draft: &mut Draft,
    grid: &Grid,
    pick: impl Fn(&Note) -> bool,
    length: Length,
) -> Result<(), Error> {
    let before = draft.notes();
    let Some(note) = before.iter().find(|n| pick(n)).cloned() else {
        return Ok(());
    };
    let pitch = note.pitch;
    let target = match length {
        Length::Longer => {
            let Some(target) = grid.next(note.end) else {
                return Ok(());
            };
            let blocked = before
                .iter()
                .any(|n| n.pitch == pitch && n.start > note.start && n.start < target);
            if target > grid.clip().end || blocked {
                return Ok(());
            }
            target
        }
        Length::Shorter => {
            let Some(target) = grid.previous(note.end) else {
                return Ok(());
            };
            if grid.next(note.start).is_none_or(|first| target < first) {
                return Ok(());
            }
            target
        }
    };
    let mut edited = draft.clone();
    let (_, mut off) = edited.items.remove(note.off);
    off.tick = target;
    edited.place(off);
    let shape = |list: &[Note]| {
        let mut v: Vec<_> = list
            .iter()
            .map(|n| (n.pitch, n.group, n.channel, n.start, n.end))
            .collect();
        v.sort_unstable();
        v
    };
    let expected: Vec<_> = before
        .iter()
        .map(|n| Note {
            end: if n.on == note.on { target } else { n.end },
            ..n.clone()
        })
        .collect();
    // Off-grid input may already overlap the same pitch; refuse a change that re-pairs it.
    if shape(&edited.notes()) != shape(&expected) {
        return Err(Error::Overlap);
    }
    *draft = edited;
    Ok(())
}

/// Moves the end of the note covering `step` to the end of `to_step`, one boundary at a
/// time, so it stops where [`resize`] stops.
pub fn resize_to(
    grid: &Grid,
    events: &[Event],
    measure: &Measure,
    pitch: u8,
    step: usize,
    to_step: usize,
) -> Result<Edit, Error> {
    check(measure, pitch, step)?;
    check(measure, pitch, to_step)?;
    let mut draft = Draft::new(events);
    resize_to_in(
        &mut draft,
        grid,
        measure,
        pitch,
        step,
        measure.bounds(to_step).1,
    )?;
    Ok(draft.finish(events.len()))
}

fn resize_to_in(
    draft: &mut Draft,
    grid: &Grid,
    measure: &Measure,
    pitch: u8,
    step: usize,
    target: u64,
) -> Result<(), Error> {
    let (start, end) = measure.bounds(step);
    let Some(note) = draft
        .notes()
        .into_iter()
        .find(|n| n.pitch == pitch && n.covers(start, end))
    else {
        return Ok(());
    };
    let find = |draft: &Draft| {
        draft
            .notes()
            .into_iter()
            .find(|n| n.pitch == pitch && n.start == note.start)
    };
    while let Some(before) = find(draft) {
        if before.end == target {
            break;
        }
        let length = if before.end < target {
            Length::Longer
        } else {
            Length::Shorter
        };
        let start = note.start;
        resize_in(
            draft,
            grid,
            |n| n.pitch == pitch && n.start == start,
            length,
        )?;
        if find(draft).is_none_or(|n| n.end == before.end) {
            break;
        }
    }
    Ok(())
}

/// One drag across the grid as one edit. `points` are the cells the pointer passed, in
/// order; steps it skipped are filled on the row interpolated between the two points.
/// The same pitch on adjacent steps joins into one note, a change of pitch starts another,
/// and a cell already holding a note is kept and breaks the joining.
pub fn draw(
    grid: &Grid,
    events: &[Event],
    measure: &Measure,
    rows: &[u8],
    points: &[(u8, usize)],
) -> Result<Edit, Error> {
    let mut cells = Vec::new();
    let mut last: Option<(usize, usize)> = None;
    for &(pitch, step) in points {
        check(measure, pitch, step)?;
        let row = rows
            .iter()
            .position(|&p| p == pitch)
            .ok_or(Error::InvalidPitch)?;
        match last {
            None => cells.push((pitch, step)),
            Some((from_row, from_step)) => {
                let distance = from_step.abs_diff(step);
                for i in 1..=distance {
                    let s = if step > from_step {
                        from_step + i
                    } else {
                        from_step - i
                    };
                    let r = (from_row as f64
                        + (row as f64 - from_row as f64) * i as f64 / distance as f64)
                        .round() as usize;
                    let cell = (rows[r], s);
                    if !cells.contains(&cell) {
                        cells.push(cell);
                    }
                }
            }
        }
        last = Some((row, step));
    }
    cells.sort_unstable();
    cells.dedup();
    let mut draft = Draft::new(events);
    let mut previous: Option<(u8, usize, usize)> = None;
    for (pitch, step) in cells {
        let (start, end) = measure.bounds(step);
        if draft
            .notes()
            .iter()
            .any(|n| n.pitch == pitch && n.covers(start, end))
        {
            previous = None;
            continue;
        }
        match previous {
            Some((p, anchor, last)) if p == pitch && last + 1 == step => {
                resize_to_in(&mut draft, grid, measure, pitch, anchor, end)?;
                previous = Some((pitch, anchor, step));
            }
            _ => {
                toggle_in(&mut draft, measure, pitch, step);
                previous = Some((pitch, step, step));
            }
        }
    }
    Ok(draft.finish(events.len()))
}
