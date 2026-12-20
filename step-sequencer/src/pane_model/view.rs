//! What a step sequencer pane draws, read from the GUI's timeline snapshot without running
//! JS: its state, and the grid of its measure with a drag in progress applied.
use super::{action::MIN_ZOOM, context::Context, pane, PANES};
use crate as seq;
use repl_extension_api::step_sequencer as api;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use timeline_view::Snapshot;

thread_local! {
    /// The last context of each pane, with what it was read from.
    static CONTEXTS: RefCell<HashMap<String, (Value, Rc<Context>)>> = RefCell::default();
}

pub struct Shown {
    /// `None` when the measure has no grid.
    pub grid: Option<api::Grid>,
    pub measure: u32,
    /// Whether a clip holds the measure before and the one after `measure`.
    pub previous_page: bool,
    pub next_page: bool,
    pub first: u32,
    pub last: u32,
    pub looping: bool,
    pub solo: bool,
    /// `None` while a script lists the rows.
    pub rows: Option<api::RowSet>,
    pub zoom: f32,
    pub error: Option<String>,
    /// Changes when the track, the measure or the edited clip's events change.
    pub content: u64,
}

/// The track the pane `instance` edits, once a call has chosen one.
pub fn track_id(instance: &str) -> Option<String> {
    PANES.with_borrow(|panes| panes.get(instance).and_then(|pane| pane.track_id.clone()))
}

/// A zoom has no effect beyond the pane, so the GUI sets it without JS.
pub fn set_zoom(instance: &str, zoom: f32) {
    PANES.with_borrow_mut(|panes| {
        let pane = panes.entry(instance.to_owned()).or_default();
        pane.zoom = f64::from(zoom).max(MIN_ZOOM);
    });
}

pub fn set_name(set: api::RowSet) -> &'static str {
    pane::set_name(row_set(set))
}

/// The pane's `action` as the argument of `repl.stepSequencer.do`.
pub fn action(action: &api::Action) -> Value {
    let cell = |&(pitch, step): &(u8, usize)| json!({"pitch": pitch, "step": step});
    match action {
        api::Action::Click { pitch, step } => json!({"click": cell(&(*pitch, *step))}),
        api::Action::Listen(pitch) => json!({ "listen": pitch }),
        api::Action::Gesture(api::Gesture::Draw(points)) => {
            json!({"draw": points.iter().map(cell).collect::<Vec<_>>()})
        }
        api::Action::Gesture(api::Gesture::Resize { pitch, step, to }) => {
            json!({"resize": {"pitch": pitch, "step": step, "toStep": to}})
        }
        api::Action::Page { next: true } => json!("page-next"),
        api::Action::Page { next: false } => json!("page-prev"),
        api::Action::Boundary { end, delta } => {
            let side = if *end { "b" } else { "a" };
            let way = if *delta > 0 { "next" } else { "prev" };
            json!(format!("{side}-{way}"))
        }
        api::Action::Loop => json!("loop"),
        api::Action::Solo => json!("solo"),
        api::Action::Rows(set) => json!({"rows": set_name(*set)}),
        api::Action::Zoom(zoom) => json!({ "zoom": zoom }),
    }
}

/// What a pane keeps across restarts with its track: the shown measure, the row set by
/// its `rows` name and the zoom.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub measure: u32,
    pub rows: String,
    pub zoom: f64,
}

impl Kept {
    /// `None` when the measure is 0 or `rows` names no row set.
    pub fn new(measure: u32, rows: String, zoom: f64) -> Option<Self> {
        (measure >= 1 && pane::set_named(&rows).is_some() && zoom.is_finite()).then_some(Self {
            measure,
            rows,
            zoom,
        })
    }
}

/// What the pane `instance` would keep, once a call or [`keep`] has made it.
pub fn kept(instance: &str) -> Option<Kept> {
    PANES.with_borrow(|panes| {
        let pane = panes.get(instance)?;
        Some(Kept {
            measure: pane.measure,
            rows: pane::set_name(pane.set).to_owned(),
            zoom: pane.zoom,
        })
    })
}

/// Puts the pane `instance` back on what it kept. A new measure is also the loop's A and B,
/// as paging there would make them.
pub fn keep(instance: &str, kept: &Kept) {
    PANES.with_borrow_mut(|panes| {
        let pane = panes.entry(instance.to_owned()).or_default();
        if pane.measure != kept.measure {
            (pane.measure, pane.a, pane.b) = (kept.measure, kept.measure, kept.measure);
        }
        pane.set = pane::set_named(&kept.rows).unwrap_or(pane.set);
        pane.zoom = kept.zoom.max(MIN_ZOOM);
    });
}

fn row_set(set: api::RowSet) -> seq::Set {
    match set {
        api::RowSet::Chromatic => seq::Set::Chromatic,
        api::RowSet::Scale => seq::Set::Scale,
        api::RowSet::Penta => seq::Set::Penta,
        api::RowSet::Chord => seq::Set::Chord,
    }
}

fn api_set(set: seq::Set) -> api::RowSet {
    match set {
        seq::Set::Chromatic => api::RowSet::Chromatic,
        seq::Set::Scale => api::RowSet::Scale,
        seq::Set::Penta => api::RowSet::Penta,
        seq::Set::Chord => api::RowSet::Chord,
    }
}

/// `track_id`'s part of a timeline snapshot, shaped as `repl.stepSequencer` reads a track;
/// kept for the pane `instance` until the snapshot's heavy part or the track's light part
/// changes.
fn context(instance: &str, snapshot: &Snapshot, track_id: &str) -> Result<Rc<Context>, String> {
    let light = &snapshot.light;
    let tracks = light["tracks"].as_array().map_or(&[][..], Vec::as_slice);
    let track = tracks
        .iter()
        .find(|track| track["trackId"] == track_id)
        .ok_or_else(|| format!("stepSequencer: no track {track_id}"))?;
    let state = &light["state"];
    let transport = ["tempo", "loopEnabled", "loopStartSamples", "loopEndSamples"]
        .map(|key| state[key].clone());
    let key = json!({"generation": snapshot.heavy.generation, "track": track,
        "transport": transport, "sampleRate": light["sampleRate"]});
    if let Some(kept) = CONTEXTS.with_borrow(|kept| {
        kept.get(instance)
            .filter(|(kept, _)| *kept == key)
            .map(|(_, context)| context.clone())
    }) {
        return Ok(kept);
    }
    let clips = track["clips"].as_array().map_or(&[][..], Vec::as_slice);
    let events: Map<String, Value> = clips
        .iter()
        .filter_map(|clip| {
            let id = clip["clipId"].as_str()?;
            Some((id.to_owned(), snapshot.midi(clip)["events"].clone()))
        })
        .collect();
    let view = &snapshot.heavy.tempo_map;
    let context = Rc::new(Context::read(
        &json!({"trackId": track_id, "events": events,
        "snapshot": {"state": state, "sampleRate": light["sampleRate"],
        "view": {"tempos": view["tempos"], "signatures": view["signatures"]},
        "tracks": [{"trackIndex": track["trackIndex"], "trackId": track_id, "clips": clips}]}}),
    )?);
    CONTEXTS.with_borrow_mut(|kept| kept.insert(instance.to_owned(), (key, context.clone())));
    Ok(context)
}

/// The pane `instance` on `track_id`; `playhead` is the timeline beat while playing.
pub fn shown(
    instance: &str,
    snapshot: &Snapshot,
    track_id: &str,
    gesture: Option<&api::Gesture>,
    playhead: Option<f64>,
) -> Shown {
    PANES.with_borrow_mut(|panes| {
        let pane = panes.entry(instance.to_owned()).or_default();
        let mut shown = Shown {
            grid: None,
            measure: pane.measure,
            previous_page: false,
            next_page: false,
            first: pane.a,
            last: pane.b,
            looping: pane.looping,
            solo: pane.solo,
            rows: pane.names.is_none().then(|| api_set(pane.set)),
            zoom: pane.zoom as f32,
            error: pane.error.clone(),
            content: 0,
        };
        let context = match context(instance, snapshot, track_id) {
            Ok(context) => context,
            Err(error) => {
                shown.error.get_or_insert(error);
                return shown;
            }
        };
        shown.previous_page = pane.measure > 1 && context.target(pane.measure - 1).is_ok();
        shown.next_page = (pane.measure.checked_add(1)).is_some_and(|m| context.target(m).is_ok());
        let target = match pane.shown(&context) {
            Ok(target) => target,
            Err(error) => {
                shown.error.get_or_insert(error);
                return shown;
            }
        };
        let mut hasher = DefaultHasher::new();
        (track_id, pane.measure, &target.clip.id).hash(&mut hasher);
        for event in &target.clip.events {
            (event.tick, &event.words).hash(&mut hasher);
        }
        shown.content = hasher.finish();
        let cursor = gesture.map_or((pane.cursor(), pane.step), |gesture| match gesture {
            api::Gesture::Draw(points) => *points.last().unwrap_or(&(pane.cursor(), pane.step)),
            api::Gesture::Resize { pitch, to, .. } => (*pitch, *to),
        });
        shown.grid = Some(grid(&target, gesture, cursor, playhead));
        shown
    })
}

fn grid(
    target: &pane::Shown,
    gesture: Option<&api::Gesture>,
    cursor: (u8, usize),
    playhead: Option<f64>,
) -> api::Grid {
    let clip = target.clip;
    let measure = &target.measure;
    let layout = &target.layout;
    let edit = gesture.and_then(|gesture| match gesture {
        api::Gesture::Draw(points) => {
            seq::draw(&clip.grid, &clip.events, measure, &layout.rows, points).ok()
        }
        api::Gesture::Resize { pitch, step, to } => {
            seq::resize_to(&clip.grid, &clip.events, measure, *pitch, *step, *to).ok()
        }
    });
    let notes = edit.map_or_else(
        || target.notes.clone(),
        |edit| seq::notes(&edit.apply(&clip.events)),
    );
    let rows = layout
        .rows
        .iter()
        .map(|&pitch| {
            let cells = seq::cells(&clip.grid, &notes, measure, pitch);
            let outside = (cells.iter().enumerate())
                .map(|(step, &cell)| layout.outside(pitch, step, cell))
                .collect();
            let ends = (0..measure.len())
                .map(|step| {
                    let (start, end) = measure.bounds(step);
                    let ends = |n: &&seq::Note| n.end > start && n.end <= end;
                    notes.iter().filter(|n| n.pitch == pitch).any(|n| ends(&n))
                })
                .collect();
            api::Row {
                pitch,
                label: target.label(pitch),
                black: target.names.is_none() && seq::black(pitch),
                cells: cells.into_iter().map(api_cell).collect(),
                outside,
                ends,
            }
        })
        .collect();
    // The rows of the clip's highest and lowest notes; rows, not pitches, so a filtered set
    // centers too.
    let spread = (target.notes.iter())
        .filter_map(|n| layout.rows.iter().position(|&p| p == n.pitch))
        .fold(None, |span: Option<(usize, usize)>, row| {
            Some(span.map_or((row, row), |(top, bottom)| (top.min(row), bottom.max(row))))
        });
    api::Grid {
        rows,
        steps: measure.len(),
        tonic: layout.tonic,
        cursor,
        playing: playhead.and_then(|beat| measure.step_at(beat)),
        spread,
    }
}

fn api_cell(cell: seq::Cell) -> api::Cell {
    match cell {
        seq::Cell::Empty => api::Cell::Empty,
        seq::Cell::Head { aligned } => api::Cell::Head { aligned },
        seq::Cell::Continuation { aligned } => api::Cell::Continuation { aligned },
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
