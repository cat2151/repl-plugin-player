//! `--e2e amen-break`: the built-in `try-amen-break` picked with the snippet keys returns
//! before its renders end; frames go on while they run, the Breakbeat pane draws `drum.wav`
//! before `result.wav` is made, and the placed result loops on the master. With the
//! transport and the engine stopped again (the app's state at Ready), a click on the
//! `result.wav` row previews the result to the master. The master is recorded without and
//! with the click: silent (or empty, while the engine is stopped) before, then sounding for
//! about the result's length. The `drum pattern` button shows the phrase in the Step Sequencer
//! while the result loops (`pattern.rs`), and a step placed there is written to the cell and
//! makes everything again (`write_back.rs`, `round_trip.rs`), also while the renders run
//! (`while_making.rs`, `grid_kept.rs`), each edit heard first (`heard.rs`), and after the cell is run again (`rerun.rs`). Then the drum kit browser
//! and the effect browser are opened from the pane with the mouse, one at a time, and the pick a stand-in player offers makes
//! everything again (`browse.rs`). The Step Sequencer's rows are the kit's sounds throughout (`kit_rows.rs`). At last the snippet is picked twice (`picked_twice.rs`). The test-owned cells are `tests/e2e/amen-break.js`.
mod browse;
mod flow;
mod grid_kept;
mod heard;
mod kit_rows;
mod overlap;
mod pattern;
mod picked_twice;
mod rerun;
mod round_trip;
mod while_making;
mod write_back;

pub(crate) use {flow::run as run_flow, overlap::run as run_overlap};

use crate::gui::dock::{
    Pane,
    e2e_engine::{call, control, listen},
    harness::{DEFAULT, Harness},
};
use crate::{control::Control, e2e_script::Script, extension::BREAKBEAT};
use eframe::egui::{
    Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Rect, Shape,
    TouchPhase, vec2,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CASE: &str = "amen-break";
const ROWS: [&str; 4] = ["drum.mid", "drum.wav", "chop.mid", "result.wav"];
/// Quieter than this is silence, as for the renders of `buffer-render`.
const SILENT_DB: f64 = -60.0;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let mut harness = Harness::with_extensions(&[]);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let recordings = [quiet_path(), heard_path()];
    let result = check(&mut harness, script, &recordings);
    crate::script_ui::enable(false);
    for path in &recordings {
        // Absent when the check stopped before recording.
        let _ = std::fs::remove_file(path);
    }
    (harness.editor.control.take().unwrap(), result)
}

fn quiet_path() -> PathBuf {
    std::env::temp_dir().join(format!("rpp-amen-break-quiet-{}.wav", std::process::id()))
}

fn heard_path() -> PathBuf {
    std::env::temp_dir().join(format!("rpp-amen-break-heard-{}.wav", std::process::id()))
}

/// The value of the cell `title`, logged.
fn cell(harness: &mut Harness, script: &Script, title: &str) -> Result<Value, String> {
    let output = control(harness)?.eval(script.cell(title)?, title)?;
    let value = serde_json::from_str(&output).unwrap_or(Value::String(output));
    control(harness)?.log.event(
        "e2e_cell",
        json!({"case": CASE, "title": title, "value": value}),
    )?;
    Ok(value)
}

/// The user's way: the `snippets` key, a filter and `Enter`; when `Enter` was pressed.
fn pick_with_keys(harness: &mut Harness) -> Instant {
    harness.editor.startup.update(true, false);
    harness.settle(DEFAULT);
    press(
        harness,
        crate::keybinds::text(crate::keybinds::Command::Snippets),
    );
    harness.settle(DEFAULT);
    harness.frame(DEFAULT, vec![eframe::egui::Event::Text("amen".into())]);
    harness.settle(DEFAULT);
    let picked = Instant::now();
    press(harness, "Enter");
    picked
}

/// Milliseconds from the pick to the snippet's steps, as frames saw them.
#[derive(Default)]
struct Progress {
    /// The snippet's cells returned (the renders go on).
    returned: Option<u128>,
    /// The `drum.wav` row drawn with its waveform while `result.wav` was not made yet.
    drum_drawn_early: Option<u128>,
    result_made: Option<u128>,
    /// The result on the first track, the transport playing.
    placed: Option<u128>,
    frames: u32,
}

/// Frames until the snippet's result is on the timeline and loops, the renders running
/// between them.
fn wait_for_result(
    harness: &mut Harness,
    script: &Script,
    picked: Instant,
) -> Result<Progress, String> {
    // Two renders, the second waiting for TONE3000's model, take a few seconds each.
    let deadline = picked + Duration::from_secs(90);
    let mut progress = Progress::default();
    let mut next_check = Instant::now();
    while progress.placed.is_none() {
        if Instant::now() >= deadline {
            return Err("The picked snippet did not place its result".into());
        }
        listen(harness, 20)?;
        progress.frames += 1;
        let at = picked.elapsed().as_millis();
        if progress.returned.is_none()
            && !harness.editor.snippet_execution.is_pending()
            && !harness.editor.script_editor.snippets_open()
        {
            progress.returned = Some(at);
        }
        let made = crate::buffers::with(|store| Ok(store.snapshot()))?.1;
        let result_made = made.iter().any(|(name, _)| name == "result.wav");
        if result_made {
            progress.result_made.get_or_insert(at);
        } else if progress.drum_drawn_early.is_none() && drawn_with_lines(harness, "drum.wav") {
            progress.drum_drawn_early = Some(at);
        }
        if result_made && Instant::now() >= next_check {
            next_check = Instant::now() + Duration::from_millis(100);
            let placed = cell(harness, script, "placed")?;
            if placed["clips"].as_f64() == Some(1.0) && placed["playing"] == true {
                progress.placed = Some(picked.elapsed().as_millis());
            }
        }
    }
    Ok(progress)
}

/// Every drawn shape, out of its groups.
fn leaves(harness: &Harness) -> Vec<Shape> {
    fn flatten(shape: &Shape, out: &mut Vec<Shape>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| flatten(s, out)),
            other => out.push(other.clone()),
        }
    }
    let mut out = Vec::new();
    for clipped in harness.shapes() {
        flatten(&clipped.shape, &mut out);
    }
    out
}

/// The frame of each row of `ROWS` drawn, by its name, with its color as RGBA.
fn row_frames(harness: &Harness) -> Vec<(&'static str, Rect, [u8; 4])> {
    let shapes = leaves(harness);
    // The innermost framed rectangle around the name: the panes' own frames hold it too.
    let frame = |at: Pos2| {
        let framed = shapes.iter().filter_map(|shape| match shape {
            Shape::Rect(rect) if rect.stroke.width > 0.0 && rect.rect.contains(at) => {
                Some((rect.rect, rect.stroke.color.to_array()))
            }
            _ => None,
        });
        framed.min_by(|a, b| a.0.area().total_cmp(&b.0.area()))
    };
    let mut found = Vec::new();
    for shape in &shapes {
        if let Shape::Text(text) = shape
            && let Some(name) = ROWS.iter().find(|name| **name == text.galley.text())
            && let Some((rect, color)) = frame(text.pos)
        {
            found.push((*name, rect, color));
        }
    }
    found
}

/// The row `name` is drawn with lines in it (a waveform), not as an empty frame.
fn drawn_with_lines(harness: &Harness, name: &str) -> bool {
    let Some((_, rect, _)) = row_frames(harness).into_iter().find(|row| row.0 == name) else {
        return false;
    };
    leaves(harness).iter().any(|shape| match shape {
        Shape::LineSegment { points, .. } => points.iter().all(|p| rect.contains(*p)),
        _ => false,
    })
}

fn press(harness: &mut Harness, text: &str) {
    let event = |pressed| crate::keybinds::key_event(text, pressed).expect("a key of A10");
    harness.frame(DEFAULT, vec![event(true)]);
    harness.frame(DEFAULT, vec![event(false)]);
}

/// The master recorded to `path` for `ms` while frames run, after `during` once.
fn record(
    harness: &mut Harness,
    script: &Script,
    path: &Path,
    ms: u64,
    during: impl FnOnce(&mut Harness) -> Result<(), String>,
) -> Result<Wav, String> {
    call(
        harness,
        script,
        "record",
        &json!({"path": path.to_string_lossy()}),
    )?;
    listen(harness, 100)?;
    during(harness)?;
    listen(harness, ms)?;
    cell(harness, script, "stop recording")?;
    Wav::read(path)
}

struct Wav {
    rate: u32,
    /// The louder channel of each frame.
    frames: Vec<f32>,
}

impl Wav {
    fn read(path: &Path) -> Result<Self, String> {
        let mut reader =
            hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let spec = reader.spec();
        if spec.sample_format != hound::SampleFormat::Float {
            return Err(format!("{}: {spec:?} is not float", path.display()));
        }
        let samples: Vec<f32> = reader
            .samples::<f32>()
            .collect::<Result<_, _>>()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let frames = (samples.chunks(usize::from(spec.channels)))
            .map(|frame| frame.iter().fold(0.0_f32, |loud, s| loud.max(s.abs())))
            .collect();
        Ok(Self {
            rate: spec.sample_rate,
            frames,
        })
    }

    fn seconds(&self) -> f64 {
        self.frames.len() as f64 / f64::from(self.rate)
    }

    fn rms_db(&self) -> f64 {
        let sum: f64 = self.frames.iter().map(|s| f64::from(*s).powi(2)).sum();
        10.0 * (sum / self.frames.len().max(1) as f64 + 1e-30).log10()
    }

    /// Seconds from the first to the last frame louder than `SILENT_DB`.
    fn sounding(&self) -> f64 {
        let floor = 10f32.powf(SILENT_DB as f32 / 20.0);
        let loud = |s: &&f32| s.abs() > floor;
        match (
            self.frames.iter().position(|s| loud(&s)),
            self.frames.iter().rposition(|s| loud(&s)),
        ) {
            (Some(first), Some(last)) => (last + 1 - first) as f64 / f64::from(self.rate),
            _ => 0.0,
        }
    }
}

/// A point inside the `result.wav` row below its name (where the pane's own test clicks),
/// scrolled into the pane's view with the wheel as a user would: the dock gives the pane
/// a section shorter than its rows.
fn scroll_to_result(harness: &mut Harness) -> Result<Pos2, String> {
    let mut seen = String::new();
    for _ in 0..40 {
        let shown = harness
            .shapes()
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == "result.wav" => {
                    Some((text.pos + vec2(60.0, 20.0), shape.clip_rect))
                }
                _ => None,
            });
        let (at, view) = shown.ok_or("No result.wav row")?;
        seen = format!("{at:?} in {view:?}");
        if view.shrink(4.0).contains(at) {
            return Ok(at);
        }
        // The row's clip is empty while it is below the view; its bottom is the view's.
        let over = Pos2::new(view.center().x, view.bottom() - 8.0);
        harness.frame(DEFAULT, vec![Event::PointerMoved(over)]);
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -24.0),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: MouseWheelSource::Wheel,
        };
        harness.frame(DEFAULT, vec![wheel]);
        harness.settle(DEFAULT);
    }
    Err(format!(
        "The wheel did not bring the result.wav row into view: {seen}"
    ))
}

/// Back to the app's state at Ready: the transport and the engine stopped.
fn stop(harness: &mut Harness, script: &Script) -> Result<(), String> {
    cell(harness, script, "stop playback")?;
    listen(harness, 300)?;
    cell(harness, script, "stop engine")?;
    Ok(())
}

fn check(harness: &mut Harness, script: &Script, recordings: &[PathBuf; 2]) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    browse::stand_in();
    let picked = pick_with_keys(harness);
    let progress = wait_for_result(harness, script, picked)?;
    if !harness.in_tree(&Pane::Extension(BREAKBEAT.into())) {
        return Err("The snippet opened no Breakbeat pane in the dock".into());
    }
    let looped = record(harness, script, &recordings[0], 1000, |_| Ok(()))?;
    let steps = json!({"returned_ms": progress.returned, "drum_drawn_early_ms": progress.drum_drawn_early,
        "result_made_ms": progress.result_made, "placed_ms": progress.placed,
        "frames": progress.frames, "looped_db": looped.rms_db()});
    control(harness)?
        .log
        .event("amen_break_steps", steps.clone())?;
    // The cells return before the renders end, the pane shows drum.wav before the result
    // exists, and the placed result loops.
    let returned_early = progress
        .returned
        .is_some_and(|r| Some(r) < progress.result_made);
    if !returned_early || progress.drum_drawn_early.is_none() || looped.rms_db() <= SILENT_DB {
        return Err(format!("The snippet's steps: {steps}"));
    }
    pattern::check(harness, script, &recordings[0])?;
    kit_rows::check(harness, script)?;
    write_back::check(harness, script, &recordings[0])?;
    while_making::check(harness, script)?;
    rerun::check(harness, script, &recordings[0])?;
    grid_kept::check(harness, script)?;
    heard::check(harness, script, &recordings[0])?;
    let first_kit = pattern::kit(harness, script)?;
    stop(harness, script)?;
    preview_result(harness, script, recordings, json!(null))?;
    for browsed in browse::BROWSED {
        browse::browse(harness, script, browsed)?;
        // The pattern is auditioned with the kit picked.
        let kit = pattern::kit(harness, script)?;
        if kit == first_kit {
            return Err(format!("The pattern still plays {kit} after a pick"));
        }
        kit_rows::check(harness, script)?;
        stop(harness, script)?;
        preview_result(harness, script, recordings, json!(browsed.0))?;
    }
    round_trip::check(harness, script)?;
    picked_twice::check(harness, script)
}

/// With the transport and the engine stopped, every row drawn once and a click on the
/// `result.wav` row previewing it to the master for about its length; logged with `choice`,
/// what was browsed for before.
fn preview_result(
    harness: &mut Harness,
    script: &Script,
    recordings: &[PathBuf; 2],
    choice: Value,
) -> Result<(), String> {
    let state = cell(harness, script, "state")?;
    let names: Vec<&str> = (state["buffers"].as_array())
        .ok_or(format!("No buffer list: {state}"))?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let slices = names.iter().filter(|n| n.starts_with("slice-")).count();
    let missing: Vec<_> = ROWS.iter().filter(|name| !names.contains(name)).collect();
    // The click alone has to make the preview sound with the engine stopped.
    if !missing.is_empty()
        || slices == 0
        || state["clips"] != 1
        || state["playing"] != false
        || state["engine"] != false
    {
        return Err(format!("After the snippet: {state}"));
    }
    let result = Wav::read(Path::new(
        state["result"].as_str().ok_or("No result.wav path")?,
    ))?;
    listen(harness, 200)?;
    let drawn: Vec<usize> = ROWS
        .iter()
        .map(|row| harness.text_rects(row).len())
        .collect();
    if drawn != [1; 4] {
        return Err(format!("The rows {ROWS:?} are drawn {drawn:?} times"));
    }
    let at = scroll_to_result(harness)?;

    let quiet = record(harness, script, &recordings[0], 500, |_| Ok(()))?;
    let mut previewed = None;
    let heard = record(
        harness,
        script,
        &recordings[1],
        (result.seconds() * 1000.0) as u64 + 800,
        |harness| {
            harness.click(at, PointerButton::Primary);
            previewed = crate::buffers::preview::previewing();
            Ok(())
        },
    )?;
    let after = crate::buffers::preview::previewing();
    let playing = cell(harness, script, "state")?["playing"].clone();
    let case = json!({"slices": slices, "result_seconds": result.seconds(),
        "quiet_frames": quiet.frames.len(), "quiet_db": quiet.rms_db(), "heard_db": heard.rms_db(),
        "heard_seconds": heard.sounding(), "previewed": previewed, "after": after,
        "playing": playing, "clicked": [at.x, at.y], "choice": choice});
    control(harness)?
        .log
        .event("amen_break_preview", case.clone())?;
    let length = heard.sounding() / result.seconds();
    if previewed.as_deref() != Some("result.wav")
        || after.is_some()
        || playing != false
        || quiet.rms_db() > SILENT_DB
        || heard.rms_db() <= SILENT_DB
        || !(0.9..=1.05).contains(&length)
    {
        return Err(format!("The preview of result.wav: {case}"));
    }
    Ok(())
}
