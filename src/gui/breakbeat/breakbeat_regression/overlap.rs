//! `--e2e amen-break-overlap`: the user's ways of making the amen break sound while it loops,
//! while it is made again, the drum pattern asked for meanwhile, and when the snippet is picked again, each with the master recorded
//! and the transport, the preview and the render sampled while frames run. A scene logs, for
//! each span of one state, how long it lasted and how loud the master was, so that a loop and
//! a preview sounding at once, a render heard on the master and a refused play show in the log.
//! One source sounds at a time: no scene may have the loop and a preview at once, an error in
//! the results or the pane, a click previewing while the buffers are made again, a making
//! left unplaced, or a refused render.
use super::{Wav, browse, cell, pattern, pick_with_keys, press, wait_for_result};
use crate::control::Control;
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{call, control, listen},
    harness::{DEFAULT, Harness},
};
use eframe::egui::PointerButton;
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

const CASE: &str = "amen-break-overlap";

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    run_recorded(app, script, CASE, scenes)
}

/// Runs `check` on the app's GUI with a path for its recordings, removed afterwards.
pub(super) fn run_recorded(
    app: Control,
    script: &Script,
    case: &str,
    check: fn(&mut Harness, &Script, &Path) -> Result<(), String>,
) -> (Control, Result<(), String>) {
    let mut harness = Harness::with_extensions(&[]);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let path = std::env::temp_dir().join(format!("rpp-{case}-{}.wav", std::process::id()));
    let result = check(&mut harness, script, &path);
    crate::script_ui::enable(false);
    // Absent when the check stopped before recording.
    let _ = std::fs::remove_file(&path);
    (harness.editor.control.take().unwrap(), result)
}

/// The state at one frame, `ms` after the scene began.
struct Sample {
    ms: u64,
    playing: bool,
    previewing: Option<String>,
    render: String,
    renders: u64,
    refused: u64,
    errors: usize,
    /// `repl.buffers.making()`.
    making: bool,
}

impl Sample {
    /// What sounds on the master by the state: the loop, the preview, a render running.
    fn sources(&self) -> String {
        let mut sources = Vec::new();
        if self.playing {
            sources.push("loop".to_owned());
        }
        if let Some(name) = &self.previewing {
            sources.push(format!("preview {name}"));
        }
        if self.render == "running" {
            sources.push("render".to_owned());
        }
        sources.join(" + ")
    }
}

/// One scene's samples and the steps taken in it.
struct Scene {
    name: &'static str,
    began: Instant,
    samples: Vec<Sample>,
    steps: Vec<Value>,
    errors_before: usize,
}

impl Scene {
    fn begin(
        harness: &mut Harness,
        script: &Script,
        path: &Path,
        name: &'static str,
    ) -> Result<Self, String> {
        call(
            harness,
            script,
            "record",
            &json!({"path": path.to_string_lossy()}),
        )?;
        let errors_before = control(harness)?.results.iter().filter(|r| r.error).count();
        harness.editor.error.clear();
        Ok(Self {
            name,
            began: Instant::now(),
            samples: Vec::new(),
            steps: Vec::new(),
            errors_before,
        })
    }

    fn ms(&self) -> u64 {
        self.began.elapsed().as_millis() as u64
    }

    fn step(&mut self, what: &str) {
        self.steps.push(json!({"ms": self.ms(), "step": what}));
    }

    /// Samples the state while frames run for `ms`, or until `done` holds for a sample.
    fn watch(
        &mut self,
        harness: &mut Harness,
        script: &Script,
        ms: u64,
        mut done: impl FnMut(&Sample) -> bool,
    ) -> Result<bool, String> {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            listen(harness, 30)?;
            let sample = self.sample(harness, script)?;
            let finished = done(&sample);
            self.samples.push(sample);
            if finished {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn sample(&self, harness: &mut Harness, script: &Script) -> Result<Sample, String> {
        let code = script.cell("sample")?;
        let output = control(harness)?.eval(code, "sample")?;
        let value: Value =
            serde_json::from_str(&output).map_err(|e| format!("sample: {e}: {output}"))?;
        let errors = control(harness)?.results.iter().filter(|r| r.error).count();
        Ok(Sample {
            ms: self.ms(),
            playing: value["playing"] == true,
            previewing: crate::buffers::preview::previewing(),
            render: value["render"].as_str().unwrap_or_default().to_owned(),
            renders: value["renders"].as_u64().unwrap_or_default(),
            refused: value["refused"].as_u64().unwrap_or_default(),
            errors: errors - self.errors_before,
            making: value["making"] == true,
        })
    }

    /// Logs each span of one state with the master's loudness in it.
    fn end(self, harness: &mut Harness, script: &Script, path: &Path) -> Result<Value, String> {
        cell(harness, script, "stop recording")?;
        let wav = Wav::read(path)?;
        let mut spans: Vec<Value> = Vec::new();
        let mut from = 0;
        for i in 0..self.samples.len() {
            let last = i + 1 == self.samples.len();
            let key = |s: &Sample| (s.sources(), s.renders, s.refused, s.errors, s.making);
            if !last && key(&self.samples[i + 1]) == key(&self.samples[from]) {
                continue;
            }
            let start = if from == 0 {
                0
            } else {
                self.samples[from - 1].ms
            };
            let end = self.samples[i].ms;
            let s = &self.samples[from];
            spans.push(
                json!({"from_ms": start, "to_ms": end, "sources": s.sources(),
                "renders": s.renders, "refused": s.refused, "errors": s.errors,
                "making": s.making, "db": window_db(&wav, start, end)}),
            );
            from = i + 1;
        }
        let overlap_ms: u64 = (self.samples.windows(2))
            .filter(|w| w[1].playing && w[1].previewing.is_some())
            .map(|w| w[1].ms - w[0].ms)
            .sum();
        // A preview begun while the buffers are made again: a click that was not refused.
        let previewed_while_making = (self.samples.windows(2))
            .filter(|w| w[0].making && w[1].making && w[1].previewing.is_some())
            .filter(|w| w[0].previewing.is_none() || w[0].previewing != w[1].previewing)
            .count();
        let refused = self.samples.last().map_or(0, |s| s.refused);
        let refused_before = self.samples.first().map_or(0, |s| s.refused);
        let errors: Vec<String> = (control(harness)?.results.iter().filter(|r| r.error))
            .skip(self.errors_before)
            .map(|r| r.body.clone())
            .collect();
        // Old clips or render tracks left behind would sound with the new loop.
        let placed = cell(harness, script, "placed")?;
        let tracks = cell(harness, script, "sample")?["tracks"].clone();
        let details = json!({"case": CASE, "scene": self.name, "steps": self.steps,
            "spans": spans, "loop_and_preview_ms": overlap_ms, "errors": errors,
            "previewed_while_making": previewed_while_making,
            "refused_in_scene": refused - refused_before,
            "clips_after": placed["clips"], "tracks_after": tracks,
            "pane_error": harness.editor.error, "recorded_seconds": wav.seconds()});
        control(harness)?
            .log
            .event("amen_break_overlap", details.clone())?;
        Ok(details)
    }
}

/// What breaks "one source at a time" in a scene's logged `details`; `placed` is whether
/// a making the scene began ended with the loop playing its result.
fn faults(details: &Value, placed: bool) -> Vec<String> {
    let scene = details["scene"].as_str().unwrap_or_default();
    let mut faults = Vec::new();
    if details["loop_and_preview_ms"] != 0 {
        faults.push(format!(
            "loop and preview for {} ms",
            details["loop_and_preview_ms"]
        ));
    }
    if details["errors"].as_array().is_none_or(|e| !e.is_empty()) {
        faults.push(format!("errors {}", details["errors"]));
    }
    if details["pane_error"] != "" {
        faults.push(format!("pane error {}", details["pane_error"]));
    }
    if details["previewed_while_making"] != 0 {
        faults.push(format!(
            "{} previews begun while making",
            details["previewed_while_making"]
        ));
    }
    if details["refused_in_scene"] != 0 {
        faults.push(format!("{} renders refused", details["refused_in_scene"]));
    }
    if !placed {
        faults.push("the making did not place its result".into());
    }
    faults
        .into_iter()
        .map(|fault| format!("{scene}: {fault}"))
        .collect()
}

/// The RMS in dB of the recording from `from` to `to` ms, null when it holds no frames there.
fn window_db(wav: &Wav, from: u64, to: u64) -> Value {
    let at = |ms: u64| ((ms * u64::from(wav.rate) / 1000) as usize).min(wav.frames.len());
    let frames = &wav.frames[at(from)..at(to)];
    if frames.is_empty() {
        return Value::Null;
    }
    let sum: f64 = frames.iter().map(|s| f64::from(*s).powi(2)).sum();
    json!((10.0 * (sum / frames.len() as f64 + 1e-30).log10() * 10.0).round() / 10.0)
}

fn left_click(harness: &mut Harness, row: &str) -> Result<(), String> {
    let at = browse::scroll_to(harness, row)?;
    harness.click(at, PointerButton::Primary);
    Ok(())
}

fn scenes(harness: &mut Harness, script: &Script, path: &Path) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    browse::stand_in();
    let bound = cell(harness, script, "startup keys")?;
    if bound
        .as_array()
        .is_none_or(|keys| !keys.iter().any(|k| k == "Ctrl+P"))
    {
        return Err(format!("Ctrl+P does not run play-loop.js: {bound}"));
    }
    cell(harness, script, "watch renders")?;
    let picked = pick_with_keys(harness);
    wait_for_result(harness, script, picked)?;
    let mut faults_all = Vec::new();

    // 1. A row clicked while the result loops.
    let mut scene = Scene::begin(harness, script, path, "1 click while looping")?;
    scene.watch(harness, script, 500, |_| false)?;
    scene.step("click result.wav");
    left_click(harness, "result.wav")?;
    scene.watch(harness, script, 2500, |_| false)?;
    faults_all.extend(faults(&scene.end(harness, script, path)?, true));

    // 2. Another row, then the same row twice, while a preview sounds.
    let mut scene = Scene::begin(harness, script, path, "2 clicks while previewing")?;
    scene.step("click result.wav");
    left_click(harness, "result.wav")?;
    scene.watch(harness, script, 400, |_| false)?;
    scene.step("click drum.wav");
    left_click(harness, "drum.wav")?;
    scene.watch(harness, script, 400, |_| false)?;
    scene.step("click drum.wav again");
    left_click(harness, "drum.wav")?;
    scene.watch(harness, script, 3000, |_| false)?;
    faults_all.extend(faults(&scene.end(harness, script, path)?, true));

    // 3 and 4. Rows clicked while the kit makes everything again, through the loop starting.
    let mut scene = Scene::begin(harness, script, path, "3a clicks while making again")?;
    let renders = scene.sample(harness, script)?.renders;
    scene.step("browse kit");
    let asked = browse::ask(harness, ("kit", "drum.mid"))?;
    let making = scene.watch(harness, script, 20_000, |s| {
        s.render == "running" && s.renders > renders
    })?;
    if !making {
        return Err(format!(
            "{CASE}: no render began after browsing for the kit"
        ));
    }
    let mut placed = false;
    let mut clicks = 0;
    while !placed && asked.clicked.elapsed() < Duration::from_secs(60) {
        scene.step("click drum.wav");
        left_click(harness, "drum.wav")?;
        clicks += 1;
        placed = scene.watch(harness, script, 300, |s| placed_after(s, renders + 1))?;
    }
    scene.step(if placed {
        "placed"
    } else {
        "not placed in 60 s"
    });
    scene.watch(harness, script, 2000, |_| false)?;
    faults_all.extend(faults(&scene.end(harness, script, path)?, placed));
    control(harness)?
        .log
        .event("amen_break_overlap_clicks", json!({"clicks": clicks}))?;

    // 3. Ctrl+P while the effect makes everything again.
    let mut scene = Scene::begin(harness, script, path, "3b Ctrl+P while making again")?;
    let renders = scene.sample(harness, script)?.renders;
    scene.step("browse effect");
    let asked = browse::ask(harness, ("effect", "drum.wav"))?;
    scene.watch(harness, script, 20_000, |s| {
        s.render == "running" && s.renders > renders
    })?;
    scene.watch(harness, script, 200, |_| false)?;
    scene.step("Ctrl+P");
    press(harness, "Ctrl+P");
    let placed = scene.watch(
        harness,
        script,
        60_000_u64.saturating_sub(asked.clicked.elapsed().as_millis() as u64),
        |s| placed_after(s, renders + 1),
    )?;
    scene.step(if placed {
        "placed"
    } else {
        "not placed in 60 s"
    });
    scene.watch(harness, script, 2000, |_| false)?;
    faults_all.extend(faults(&scene.end(harness, script, path)?, placed));

    // 4. The drum pattern asked for while the kit makes everything again: the render's open
    // history step takes back what is made meanwhile, so the pattern has to come after it.
    let mut scene = Scene::begin(harness, script, path, "4 drum pattern while making again")?;
    let renders = scene.sample(harness, script)?.renders;
    scene.step("browse kit");
    browse::ask(harness, ("kit", "drum.mid"))?;
    scene.watch(harness, script, 20_000, |s| {
        s.render == "running" && s.renders > renders
    })?;
    scene.step("click drum pattern");
    pattern::click(harness)?;
    let placed = scene.watch(harness, script, 60_000, |s| placed_after(s, renders + 1))?;
    scene.step(if placed {
        "placed"
    } else {
        "not placed in 60 s"
    });
    pattern::wait_shown(harness, script)?;
    scene.watch(harness, script, 2000, |_| false)?;
    faults_all.extend(faults(&scene.end(harness, script, path)?, placed));

    // 5. The snippet picked again while a preview sounds, then again while it makes: the
    // second pick waits for the first making and then makes everything once more.
    let mut scene = Scene::begin(harness, script, path, "5 snippet picked again")?;
    if !scene.sample(harness, script)?.playing {
        scene.step("Ctrl+P");
        press(harness, "Ctrl+P");
        scene.watch(harness, script, 1000, |_| false)?;
    }
    let renders = scene.sample(harness, script)?.renders;
    scene.step("click drum.wav");
    left_click(harness, "drum.wav")?;
    scene.watch(harness, script, 300, |_| false)?;
    scene.step("pick snippet");
    pick_with_keys(harness);
    scene.watch(harness, script, 20_000, |s| {
        s.render == "running" && s.renders > renders
    })?;
    scene.watch(harness, script, 300, |_| false)?;
    scene.step("pick snippet while making");
    pick_with_keys(harness);
    let placed = scene.watch(harness, script, 120_000, |s| placed_after(s, renders + 2))?;
    scene.step(if placed {
        "placed"
    } else {
        "not placed in 120 s"
    });
    scene.watch(harness, script, 3000, |_| false)?;
    faults_all.extend(faults(&scene.end(harness, script, path)?, placed));

    cell(harness, script, "stop playback")?;
    listen(harness, 300)?;
    cell(harness, script, "stop engine")?;
    if faults_all.is_empty() {
        Ok(())
    } else {
        Err(format!("{CASE}: {}", faults_all.join("; ")))
    }
}

/// The making is over and its result loops, `renders` renders having begun (a making starts
/// at least one).
fn placed_after(sample: &Sample, renders: u64) -> bool {
    sample.playing && !sample.making && sample.renders >= renders && sample.render != "running"
}
