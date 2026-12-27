//! The row of the drums without the effects: a click makes `drum-dry.wav` and previews it, the
//! master sounding that WAV and, after a click on `drum.wav`, the other one. An edit while it is
//! made cancels it and takes it away, and the next click makes it of the phrase edited. Another
//! kit takes it away too; another effect leaves it.
use super::{
    Wav, browse, cell, record,
    while_making::{errors, heads, wait_made},
    write_back,
};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::Harness,
};
use eframe::egui::{PointerButton, Pos2};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) const DRY: &str = "drum-dry.wav";
const DRUM: &str = "drum.wav";
/// How far below what it is compared with a difference is for the two to be the same sound.
const SAME_DB: f64 = -30.0;
/// The kit's samples go on from the disk past this, a little otherwise at each render.
const STEADY_SECONDS: f64 = 2.3;

fn click(harness: &mut Harness, row: &str) -> Result<(), String> {
    let at = browse::scroll_to(harness, row)?;
    harness.click(at, PointerButton::Primary);
    Ok(())
}

/// Clicks the row, not made yet, and frames until it is made and previewed.
pub(super) fn make(harness: &mut Harness) -> Result<Arc<Vec<u8>>, String> {
    if browse::buffer(DRY)?.is_some() {
        return Err(format!("{DRY} is there before the click"));
    }
    click(harness, DRY)?;
    let clicked = Instant::now();
    while crate::buffers::preview::previewing().as_deref() != Some(DRY) {
        if clicked.elapsed() > Duration::from_secs(30) {
            let error = &harness.editor.error;
            return Err(format!("{DRY} is not previewed after the click: {error:?}"));
        }
        listen(harness, 10)?;
    }
    control(harness)?.log.event(
        "amen_break_dry_made",
        json!({"ms": clicked.elapsed().as_millis()}),
    )?;
    browse::buffer(DRY)?.ok_or(format!("No {DRY} while it is previewed"))
}

pub(super) fn wav(name: &str) -> Result<Wav, String> {
    let bytes = browse::buffer(name)?.ok_or(format!("No {name}"))?;
    Wav::decode(&bytes).map_err(|e| format!("{name}: {e}"))
}

/// A sixteenth of `drum.mid` in seconds.
fn step_seconds() -> Result<f64, String> {
    let bytes = browse::buffer("drum.mid")?.ok_or("No drum.mid")?;
    let smf = midly::Smf::parse(&bytes).map_err(|e| format!("drum.mid: {e}"))?;
    let tempo = (smf.tracks.iter().flatten()).find_map(|event| match event.kind {
        midly::TrackEventKind::Meta(midly::MetaMessage::Tempo(tempo)) => Some(u32::from(tempo)),
        _ => None,
    });
    Ok(f64::from(tempo.unwrap_or(500_000)) / 4e6)
}

/// How loud the difference between the head of `wav` and the best place for it in `heard` is,
/// in dB of that head: 0 at most.
fn difference_db(heard: &Wav, wav: &Wav) -> f64 {
    let head = &wav.frames[..wav.frames.len().min(wav.rate as usize / 2)];
    let own: f64 = head.iter().map(|v| f64::from(*v).powi(2)).sum();
    let least = (heard.frames.windows(head.len())).fold(own, |least, at| {
        let mut sum = 0.0;
        // Most places are given up within the first frames.
        for (a, b) in at.iter().zip(head) {
            sum += f64::from(a - b).powi(2);
            if sum >= least {
                return least;
            }
        }
        sum
    });
    10.0 * (least / own + 1e-30).log10()
}

/// The first second at which the two differ, before STEADY_SECONDS.
pub(super) fn differ_from(a: &Wav, b: &Wav) -> Option<f64> {
    let steady = (STEADY_SECONDS * f64::from(a.rate)) as usize;
    let frames = a.frames.iter().zip(&b.frames).take(steady);
    let mut differing = frames
        .enumerate()
        .filter(|(_, (a, b))| (*a - *b).abs() > 0.01);
    differing
        .next()
        .map(|(at, _)| at as f64 / f64::from(a.rate))
}

/// Clicks an empty cell of the pitch `pitch`: the step placed and the point clicked.
fn place(harness: &mut Harness, script: &Script, pitch: f64) -> Result<(f64, Pos2), String> {
    let (step, _, at) = write_back::empty_cell_where(harness, script, |_, of| of as f64 == pitch)?;
    harness.click(at, PointerButton::Primary);
    Ok((step as f64, at))
}

/// From the result looping and back to it, with the phrase as it was; the buffer then.
pub(super) fn check(
    harness: &mut Harness,
    script: &Script,
    path: &Path,
) -> Result<Arc<Vec<u8>>, String> {
    let errors_before = errors(harness)?.len();
    harness.editor.error.clear();
    let start = heads(harness, script)?;
    // Of a note the phrase has, so one the kit plays.
    let pitch = start.last().ok_or("The pattern has no note")?.1;

    // Made and heard, then the other row clicked while it sounds, and it again.
    let mut switched = Vec::new();
    let mut previewed = Vec::new();
    let heard = record(harness, script, path, 800, |harness| {
        make(harness).map(drop)
    })?;
    switched.push([wav(DRY)?, wav(DRUM)?].map(|row| difference_db(&heard, &row)));
    for row in [DRUM, DRY] {
        let heard = record(harness, script, path, 800, |harness| {
            click(harness, row)?;
            previewed.push(crate::buffers::preview::previewing());
            Ok(())
        })?;
        switched.push([wav(DRY)?, wav(DRUM)?].map(|row| difference_db(&heard, &row)));
    }
    let before = wav(DRY)?;

    // A note placed takes it away; one placed while it is made anew cancels that render.
    let mut placed = vec![place(harness, script, pitch)?];
    wait_made(harness, script)?;
    let taken_away = browse::buffer(DRY)?.is_none();
    click(harness, DRY)?;
    let clicked = Instant::now();
    while cell(harness, script, "history step open")? != json!(true) {
        if clicked.elapsed() > Duration::from_secs(20) {
            return Err(format!("No render began after the click on {DRY}"));
        }
        listen(harness, 10)?;
    }
    let rendering = crate::buffers::making() && browse::buffer(DRY)?.is_none();
    placed.push(place(harness, script, pitch)?);
    wait_made(harness, script)?;
    let cancelled = browse::buffer(DRY)?.is_none();
    make(harness)?;
    let after = wav(DRY)?;
    let step = placed
        .iter()
        .fold(f64::MAX, |first, (step, _)| first.min(*step));
    let placed_seconds = step * step_seconds()?;
    let differ = differ_from(&before, &after);

    // A click on a note takes it out.
    for (_, at) in &placed {
        harness.click(*at, PointerButton::Primary);
        listen(harness, 100)?;
    }
    wait_made(harness, script)?;
    let back = heads(harness, script)?;
    let last = make(harness)?;

    let errors = errors(harness)?.split_off(errors_before);
    let case: Value = json!({"switched_db": switched, "previewed": previewed,
        "taken_away": taken_away, "rendering": rendering, "cancelled": cancelled,
        "placed_seconds": placed_seconds, "differ_seconds": differ,
        "errors": errors, "pane_error": harness.editor.error});
    control(harness)?
        .log
        .event("amen_break_dry", case.clone())?;
    let [dry, drum, again] = switched[..] else {
        return Err(format!("Not three clicks: {case}"));
    };
    let sounds = |own: f64, other: f64| own < SAME_DB && other > SAME_DB / 2.0;
    if !sounds(dry[0], dry[1])
        || !sounds(drum[1], drum[0])
        || !sounds(again[0], again[1])
        || previewed != [Some(DRUM.to_owned()), Some(DRY.to_owned())]
        || !taken_away
        || !rendering
        || !cancelled
        || differ.is_none_or(|at| (at - placed_seconds).abs() > 0.05)
        || back != start
        || !errors.is_empty()
        || !harness.editor.error.is_empty()
    {
        return Err(format!("The drums without the effects: {case}"));
    }
    Ok(last)
}

/// After a browse for `key`: the kit takes `before` away and another is made, the effect
/// leaves it.
pub(super) fn after_browse(
    harness: &mut Harness,
    key: &str,
    before: &Arc<Vec<u8>>,
) -> Result<Arc<Vec<u8>>, String> {
    let kept = browse::buffer(DRY)?;
    if key == "effect" {
        return match kept {
            Some(now) if Arc::ptr_eq(&now, before) => Ok(now),
            _ => Err(format!("{DRY} is not the same after another effect")),
        };
    }
    if kept.is_some() {
        return Err(format!("{DRY} is still there after another {key}"));
    }
    let made = make(harness)?;
    let differ = differ_from(&Wav::decode(before)?, &Wav::decode(&made)?);
    control(harness)?.log.event(
        "amen_break_dry_kit",
        json!({"key": key, "differ_seconds": differ}),
    )?;
    if differ.is_none() {
        return Err(format!("{DRY} sounds the same with another {key}"));
    }
    Ok(made)
}
