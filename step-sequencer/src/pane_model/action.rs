//! Actions on a pane and the effects JS does for them: a clip edit, Note Offs for notes an
//! edit cut while they sound, an audition, the track's solo and transport playback.
use super::{
    context::{Clip, Context},
    pane::{Harmony, Pane},
};
use crate as seq;
use serde_json::{json, Value};

pub enum Action {
    /// Rows down (positive) or up; steps right or left.
    Move {
        rows: isize,
        steps: isize,
    },
    Octave {
        up: bool,
    },
    Toggle,
    Resize(seq::Length),
    Page {
        next: bool,
    },
    /// `None` steps to the next set.
    Rows(Option<seq::Set>),
    Boundary {
        end: bool,
        delta: i32,
    },
    Loop,
    Solo,
    Play,
    Stop,
    Undo,
    Cancel,
    Click {
        pitch: u8,
        step: usize,
    },
    Listen(u8),
    Draw(Vec<(u8, usize)>),
    ResizeTo {
        pitch: u8,
        step: usize,
        to: usize,
    },
    Zoom(f64),
    Harmony(Harmony),
}

impl Action {
    /// A command name (as `keybinds.toml` names them without `step_sequencer_`) or one of
    /// `{click}`, `{listen}`, `{rows}`, `{draw}`, `{resize}`, `{zoom}`, `{harmony}`.
    pub fn parse(value: &Value) -> Result<Self, String> {
        if let Some(name) = value.as_str() {
            return Ok(match name {
                "row-next" => Self::Move { rows: 1, steps: 0 },
                "row-prev" => Self::Move { rows: -1, steps: 0 },
                "step-next" => Self::Move { rows: 0, steps: 1 },
                "step-prev" => Self::Move { rows: 0, steps: -1 },
                "octave-up" => Self::Octave { up: true },
                "octave-down" => Self::Octave { up: false },
                "toggle" => Self::Toggle,
                "extend" => Self::Resize(seq::Length::Longer),
                "shorten" => Self::Resize(seq::Length::Shorter),
                "page-next" => Self::Page { next: true },
                "page-prev" => Self::Page { next: false },
                "filter" => Self::Rows(None),
                "a-prev" => Self::Boundary {
                    end: false,
                    delta: -1,
                },
                "a-next" => Self::Boundary {
                    end: false,
                    delta: 1,
                },
                "b-prev" => Self::Boundary {
                    end: true,
                    delta: -1,
                },
                "b-next" => Self::Boundary {
                    end: true,
                    delta: 1,
                },
                "loop" => Self::Loop,
                "solo" => Self::Solo,
                "play" => Self::Play,
                "stop" => Self::Stop,
                "undo" => Self::Undo,
                "cancel" => Self::Cancel,
                other => return Err(format!("stepSequencer: unknown action {other}")),
            });
        }
        let cell = |v: &Value| -> Result<(u8, usize), String> {
            Ok((pitch(&v["pitch"])?, step(&v["step"])?))
        };
        if let Some(v) = value.get("click") {
            let (pitch, step) = cell(v)?;
            return Ok(Self::Click { pitch, step });
        }
        if let Some(v) = value.get("listen") {
            return Ok(Self::Listen(pitch(v)?));
        }
        if let Some(v) = value.get("rows") {
            let set = (v.as_str().and_then(super::pane::set_named))
                .ok_or("rows: chromatic, scale, penta or chord")?;
            return Ok(Self::Rows(Some(set)));
        }
        if let Some(v) = value.get("draw") {
            let points = v.as_array().ok_or("draw: [{pitch, step}, ...]")?;
            return Ok(Self::Draw(
                points.iter().map(cell).collect::<Result<_, _>>()?,
            ));
        }
        if let Some(v) = value.get("resize") {
            let (pitch, step) = cell(v)?;
            return Ok(Self::ResizeTo {
                pitch,
                step,
                to: self::step(&v["toStep"])?,
            });
        }
        if let Some(v) = value.get("zoom") {
            let zoom = v.as_f64().filter(|z| z.is_finite() && *z > 0.0);
            return Ok(Self::Zoom(zoom.ok_or("zoom: a positive number")?));
        }
        if let Some(v) = value.get("harmony") {
            return Ok(Self::Harmony(Harmony::parse(v)?));
        }
        Err(format!("stepSequencer: unknown action {value}"))
    }

    /// Whether the action may change the clip.
    pub fn edits(&self) -> bool {
        matches!(
            self,
            Self::Toggle
                | Self::Resize(_)
                | Self::Undo
                | Self::Click { .. }
                | Self::Draw(_)
                | Self::ResizeTo { .. }
        )
    }
}

fn pitch(value: &Value) -> Result<u8, String> {
    value
        .as_u64()
        .filter(|p| *p <= 127)
        .map(|p| p as u8)
        .ok_or_else(|| "pitch: 0..127".into())
}

fn step(value: &Value) -> Result<usize, String> {
    value
        .as_u64()
        .map(|s| s as usize)
        .ok_or_else(|| "step: 0 or more".into())
}

/// What JS does after an action, in this order.
#[derive(Default)]
pub struct Effects {
    write: Option<Value>,
    note_offs: Vec<Value>,
    undo: bool,
    stop_audition: bool,
    audition: Option<Value>,
    solo: Vec<Value>,
    play: Option<Value>,
    stop: bool,
    clear_loop: bool,
}

impl Effects {
    fn json(self) -> Value {
        json!({"write":self.write, "noteOffs":self.note_offs, "undo":self.undo,
            "stopAudition":self.stop_audition, "audition":self.audition, "solo":self.solo,
            "play":self.play, "stop":self.stop, "clearLoop":self.clear_loop})
    }
}

/// `target` is `{trackId?, measure?, notes?}`; the track is already the context's.
pub fn select(pane: &mut Pane, context: &Context, target: &Value) -> Result<Value, String> {
    let mut effects = Effects::default();
    let result = (|| {
        if let Some(notes) = target.get("notes").filter(|n| !n.is_null()) {
            pane.names = super::pane::names(notes)?;
        }
        if let Some(measure) = target.get("measure").filter(|m| !m.is_null()) {
            let measure = measure
                .as_u64()
                .filter(|m| (1..=u64::from(u32::MAX)).contains(m))
                .ok_or("measure: 1 or more")? as u32;
            (pane.measure, pane.a, pane.b) = (measure, measure, measure);
        }
        restart(pane, context, &mut effects)
    })();
    pane.error = result.err();
    Ok(effects.json())
}

pub fn apply(pane: &mut Pane, context: &Context, action: Action) -> Value {
    let mut effects = Effects::default();
    pane.error = run(pane, context, action, &mut effects).err();
    effects.json()
}

fn run(
    pane: &mut Pane,
    context: &Context,
    action: Action,
    effects: &mut Effects,
) -> Result<(), String> {
    match action {
        Action::Move { rows, steps } => {
            let shown = pane.shown(context)?;
            pane.pitch = seq::move_row(&shown.layout.rows, pane.cursor(), rows).or(pane.pitch);
            let last = shown.measure.len().saturating_sub(1);
            pane.step = pane.step.saturating_add_signed(steps).min(last);
        }
        Action::Octave { up } => {
            let shown = pane.shown(context)?;
            pane.pitch = seq::octave(&shown.layout.rows, pane.cursor(), up).or(pane.pitch);
        }
        Action::Toggle => toggle(pane, context, effects)?,
        Action::Click { pitch, step } => {
            let shown = pane.shown(context)?;
            if step >= shown.measure.len() {
                return Err(seq::Error::InvalidStep.to_string());
            }
            (pane.pitch, pane.step) = (Some(pitch), step);
            toggle(pane, context, effects)?;
        }
        Action::Resize(length) => {
            let shown = pane.shown(context)?;
            let clip = shown.clip;
            let (pitch, step) = (pane.cursor(), pane.step);
            let edit = seq::resize(
                &clip.grid,
                &clip.events,
                &shown.measure,
                pitch,
                step,
                length,
            );
            write(clip, edit.map_err(|e| e.to_string())?, context, effects);
        }
        Action::ResizeTo { pitch, step, to } => {
            let shown = pane.shown(context)?;
            let clip = shown.clip;
            let edit = seq::resize_to(&clip.grid, &clip.events, &shown.measure, pitch, step, to);
            write(clip, edit.map_err(|e| e.to_string())?, context, effects);
            (pane.pitch, pane.step) = (Some(pitch), to);
        }
        Action::Draw(points) => {
            let shown = pane.shown(context)?;
            let clip = shown.clip;
            let edit = seq::draw(
                &clip.grid,
                &clip.events,
                &shown.measure,
                &shown.layout.rows,
                &points,
            );
            write(clip, edit.map_err(|e| e.to_string())?, context, effects);
            if let Some(&(pitch, step)) = points.last() {
                (pane.pitch, pane.step) = (Some(pitch), step);
            }
        }
        Action::Listen(pitch) => {
            let shown = pane.shown(context)?;
            pane.pitch = Some(pitch);
            effects.audition = Some(audition(&shown.clip.events, pitch));
        }
        Action::Rows(_) if pane.names.is_some() => {}
        Action::Rows(set) => {
            pane.set = set.unwrap_or(pane.set.next());
            // Re-showing puts the cursor on the nearest row, the lower one on a tie.
            pane.shown(context)?;
        }
        Action::Page { next } => {
            let before = pane.measure;
            pane.measure = if next {
                pane.measure.saturating_add(1)
            } else {
                pane.measure.saturating_sub(1).max(1)
            };
            // A page with no clip is not offered (its button is off), so it stays silently.
            if context.target(pane.measure).is_err() {
                pane.measure = before;
                return Ok(());
            }
            (pane.a, pane.b) = (pane.measure, pane.measure);
            pane.shown(context)?;
            restart(pane, context, effects)?;
        }
        Action::Boundary { end, delta } => {
            let before = (pane.a, pane.b);
            if end {
                pane.b = pane.b.saturating_add_signed(delta).max(pane.a);
            } else {
                pane.a = pane.a.saturating_add_signed(delta).max(1).min(pane.b);
            }
            let inside = context.target(pane.measure).and_then(|(clip, _)| {
                clip.grid
                    .measure(pane.a)
                    .and(clip.grid.measure(pane.b))
                    .map_err(|e| e.to_string())
            });
            if let Err(error) = inside {
                (pane.a, pane.b) = before;
                return Err(error);
            }
            restart(pane, context, effects)?;
        }
        Action::Loop => {
            pane.looping = !pane.looping;
            if pane.looping {
                restart(pane, context, effects)?;
            } else {
                close(pane, context, effects);
            }
        }
        // Solo chooses what the loop sounds, so it waits for a loop.
        Action::Solo if !pane.looping => {}
        Action::Solo => {
            pane.solo = !pane.solo;
            restart(pane, context, effects)?;
        }
        Action::Play => {
            let (_, measure) = context.target(pane.measure)?;
            let beat = measure.beat(pane.step.min(measure.len().saturating_sub(1)));
            effects.play = Some(json!({"startSeconds":context.view.seconds(beat)}));
        }
        Action::Stop => {
            pane.looping = false;
            close(pane, context, effects);
            effects.stop = true;
            effects.stop_audition = true;
        }
        Action::Undo => effects.undo = true,
        Action::Cancel => effects.stop_audition = true,
        Action::Zoom(zoom) => pane.zoom = zoom.max(MIN_ZOOM),
        Action::Harmony(harmony) => pane.harmony = harmony,
    }
    Ok(())
}

/// The original grid's smallest vertical zoom; the largest depends on the pane's height.
pub(super) const MIN_ZOOM: f64 = 0.5;

fn toggle(pane: &mut Pane, context: &Context, effects: &mut Effects) -> Result<(), String> {
    let shown = pane.shown(context)?;
    let clip = shown.clip;
    let pitch = pane.cursor();
    let (edit, toggled) =
        seq::toggle(&clip.events, &shown.measure, pitch, pane.step).map_err(|e| e.to_string())?;
    if toggled == seq::Toggled::Placed {
        effects.audition = Some(audition(&clip.events, pitch));
    }
    write(clip, edit, context, effects);
    Ok(())
}

/// A short note of `pitch` on the group and channel placed notes take.
fn audition(events: &[seq::Event], pitch: u8) -> Value {
    let (group, channel) = seq::notes(events)
        .into_iter()
        .min_by_key(|n| n.on)
        .map_or((0, 0), |n| (n.group, n.channel));
    json!({"pitch":pitch, "group":group, "channel":channel})
}

/// The edit as events to remove and add, with a NOOP kept at the clip's end so removing its
/// last note does not shorten it; and Note Offs for notes the edit cut while they sound.
fn write(clip: &Clip, edit: seq::Edit, context: &Context, effects: &mut Effects) {
    if edit.is_empty() {
        return;
    }
    effects.note_offs = super::cut::note_offs(clip, &edit.apply(&clip.events), context);
    let end = clip.grid.clip().end;
    let mut add: Vec<Value> = edit
        .add
        .iter()
        .map(|e| json!({"tick":e.tick, "words":e.words}))
        .collect();
    if !clip
        .events
        .iter()
        .any(|e| e.tick == end && e.words.first() == Some(&0))
    {
        add.push(json!({"tick":end, "words":[0]}));
    }
    effects.write = Some(json!({"clipId":clip.id, "remove":edit.remove, "add":add}));
}

/// Loops A to B from A, sounding the track alone with Solo; nothing without Loop.
fn restart(pane: &mut Pane, context: &Context, effects: &mut Effects) -> Result<(), String> {
    if !pane.looping {
        return Ok(());
    }
    let (clip, _) = context.target(pane.measure)?;
    let a = clip.grid.measure(pane.a).map_err(|e| e.to_string())?;
    let b = clip.grid.measure(pane.b).map_err(|e| e.to_string())?;
    let (start, end) = (context.samples(a.start_beat), context.samples(b.end_beat));
    effects.play = Some(json!({"startSamples":start, "endSamples":end,
        "startSeconds":context.view.seconds(a.start_beat)}));
    pane.owned_loop = Some((start, end));
    let solo = pane.solo.then(|| context.track_id.clone());
    if pane.soloed != solo {
        if let Some(track) = pane.soloed.take() {
            effects.solo.push(json!({"trackId":track, "solo":false}));
        }
        if let Some(track) = &solo {
            effects.solo.push(json!({"trackId":track, "solo":true}));
        }
        pane.soloed = solo;
    }
    Ok(())
}

/// Ends the loop this pane set (stopping the transport) and its solo.
fn close(pane: &mut Pane, context: &Context, effects: &mut Effects) {
    if pane.owned_loop.is_some() && pane.owned_loop == context.engine_loop {
        effects.clear_loop = true;
        effects.stop = true;
    }
    pane.owned_loop = None;
    if let Some(track) = pane.soloed.take() {
        effects.solo.push(json!({"trackId":track, "solo":false}));
    }
}
