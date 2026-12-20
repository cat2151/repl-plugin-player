//! `--e2e amen-break-flow`: the user's way through the drum pattern in one go. The snippet is
//! picked and its `drum pattern` button clicked, a drum is added, its measure is heard at once
//! and the result loops again; another is added and taken back while everything is made
//! again; another kit is picked in the browser; the button is clicked again. The pane is looked
//! at after every frame from the first click on: it has its grid throughout. The details of
//! each step are the other checks' (`amen-break`).
use super::{
    SILENT_DB, Wav, browse, cell, grid_kept, kit_rows, overlap, pattern, pick_with_keys,
    wait_for_result, while_making, write_back,
};
use crate::control::Control;
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{call, control, listen},
    harness::{DEFAULT, Harness},
};
use eframe::egui::{PointerButton, Pos2};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

const CASE: &str = "amen-break-flow";
/// From a click to the head of the measure, while nothing renders.
const HEARD_WITHIN_MS: f64 = 150.0;
/// Recorded after a click: its last second is within the measure, or within the loop.
const RECORDED_MS: u64 = 1300;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    overlap::run_recorded(app, script, CASE, check)
}

struct Flow<'a> {
    script: &'a Script,
    path: &'a Path,
    looks: usize,
    /// What was wrong in the pane, with the step of the flow it was seen in.
    wrong: Vec<String>,
}

impl Flow<'_> {
    /// Frames until `done`, the pane looked at after each.
    fn watch(
        &mut self,
        harness: &mut Harness,
        step: &str,
        seconds: u64,
        mut done: impl FnMut(&mut Harness) -> Result<bool, String>,
    ) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(seconds);
        loop {
            listen(harness, 10)?;
            self.looks += 1;
            for fault in grid_kept::faults(harness, self.script)? {
                let fault = format!("{step}: {fault}");
                if !self.wrong.contains(&fault) {
                    self.wrong.push(fault);
                }
            }
            if done(harness)? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "{step}: not done in {seconds} s; wrong {:?}",
                    self.wrong
                ));
            }
        }
    }

    fn until_making(&mut self, harness: &mut Harness, step: &str) -> Result<(), String> {
        self.watch(harness, step, 10, |_| Ok(crate::buffers::making()))
    }

    /// Until everything is made and the result loops.
    fn until_looping(&mut self, harness: &mut Harness, step: &str) -> Result<(), String> {
        let script = self.script;
        self.watch(harness, step, 60, |harness| {
            let placed = cell(harness, script, "placed")?;
            Ok(!crate::buffers::making()
                && placed["clips"].as_f64() == Some(1.0)
                && placed["playing"] == true)
        })
    }

    /// The master's loudness in the last second of `RECORDED_MS`, after a click `at` when
    /// given; and the ms from that click to the head of the measure, when it played.
    fn recorded(
        &mut self,
        harness: &mut Harness,
        step: &str,
        at: Option<Pos2>,
    ) -> Result<(f64, Option<f64>), String> {
        let script = self.script;
        let to = json!({"path": self.path.to_string_lossy()});
        call(harness, script, "record", &to)?;
        let began = Instant::now();
        if let Some(at) = at {
            harness.click(at, PointerButton::Primary);
        }
        let mut head = None;
        self.watch(harness, step, 10, |harness| {
            let played = cell(harness, script, "measure heard")?.as_f64();
            let ms = began.elapsed().as_secs_f64() * 1000.0;
            // One in the measure played before the click is none.
            let since = played.map(|seconds| ms - seconds * 1000.0);
            head = head.or(since.filter(|ms| *ms > 0.0));
            Ok(ms >= RECORDED_MS as f64)
        })?;
        cell(harness, script, "stop recording")?;
        let Wav { rate, mut frames } = Wav::read(self.path)?;
        let last = frames.split_off(frames.len().saturating_sub(rate as usize));
        Ok((Wav { rate, frames: last }.rms_db(), head))
    }
}

fn check(harness: &mut Harness, script: &Script, path: &Path) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    browse::stand_in();
    let picked = pick_with_keys(harness);
    wait_for_result(harness, script, picked)?;
    pattern::click(harness)?;
    pattern::wait_shown(harness, script)?;
    write_back::heighten_grid(harness)?;
    let start = while_making::heads(harness, script)?;
    let first_kit = pattern::kit(harness, script)?;
    let mut flow = Flow {
        script,
        path,
        looks: 0,
        wrong: Vec::new(),
    };
    let (looped, _) = flow.recorded(harness, "the pattern opened", None)?;

    // A drum of the pattern, where it does not sound yet.
    let used = |pitch: u64| start.iter().any(|head| head.1 == pitch as f64);
    let (step, pitch, at) = write_back::empty_cell_where(harness, script, |_, pitch| used(pitch))?;
    let added = (step as f64, pitch as f64);
    let first = flow.recorded(harness, "a drum added", Some(at))?;
    flow.until_making(harness, "the measure played")?;
    flow.until_looping(harness, "made with the drum")?;
    let (looped_again, _) = flow.recorded(harness, "the result back", None)?;

    // Another, taken back while everything is made with it.
    let (step, pitch, at) = write_back::empty_cell_where(harness, script, |_, pitch| used(pitch))?;
    let other = (step as f64, pitch as f64);
    let second = flow.recorded(harness, "another added", Some(at))?;
    flow.until_making(harness, "its measure played")?;
    let held = while_making::heads(harness, script)?;
    flow.watch(harness, "a render runs", 10, |harness| {
        cell(harness, script, "history step open").map(|open| open == json!(true))
    })?;
    let third = flow.recorded(harness, "taken back while making", Some(at))?;
    flow.until_making(harness, "the measure without it played")?;
    flow.until_looping(harness, "made without it")?;
    let edited = while_making::heads(harness, script)?;
    let mml = write_back::literal(harness)?;

    browse::ask(harness, ("kit", "drum.mid"))?;
    flow.until_making(harness, "a kit picked")?;
    flow.until_looping(harness, "made with the kit")?;
    let kit = pattern::kit(harness, script)?;
    kit_rows::check(harness, script)?;

    pattern::click(harness)?;
    let (looped_at_last, _) = flow.recorded(harness, "the button again", None)?;
    grid_kept::settled(harness, script, "After the button")?;
    let last = while_making::heads(harness, script)?;

    let errors = while_making::errors(harness)?;
    let case: Value = json!({"case": CASE, "looks": flow.looks, "wrong": flow.wrong,
        "added": added, "other": other, "measures_db_ms": [first, second, third],
        "looped_db": [looped, looped_again, looped_at_last], "kits": [first_kit, kit],
        "mml": mml, "errors": errors, "pane_error": harness.editor.error});
    control(harness)?
        .log
        .event("amen_break_flow", case.clone())?;
    let soon = |(_, ms): (f64, Option<f64>)| ms.is_some_and(|ms| ms <= HEARD_WITHIN_MS);
    let sounding = [
        looped,
        looped_again,
        looped_at_last,
        first.0,
        second.0,
        third.0,
    ];
    let with_added = |heads: &[while_making::Head]| {
        heads.len() == start.len() + 1 && heads.contains(&added) && !heads.contains(&other)
    };
    if !flow.wrong.is_empty()
        || !soon(first)
        || !soon(second)
        || third.1.is_none()
        || sounding.into_iter().any(|db| db <= SILENT_DB)
        || !held.contains(&other)
        || !with_added(&edited)
        || !with_added(&last)
        || kit == first_kit
        || !errors.is_empty()
        || !harness.editor.error.is_empty()
    {
        return Err(format!(
            "The user's flow: {case}; notes {start:?} -> {held:?} -> {edited:?} -> {last:?}"
        ));
    }
    cell(harness, script, "stop playback")?;
    listen(harness, 300)?;
    cell(harness, script, "stop engine").map(drop)
}
