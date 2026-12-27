//! UI stalls with a project of many MIDI events: the tracks of `tests/e2e/timeline-load.js`
//! are imported from an SMF, then the frames run while the transport is stopped, while a
//! loop plays, and while an event list and a step sequencer edit an imported track. Each
//! frame does what `App::ui` does with the engine: poll, and every 100 ms observe and read
//! the timeline. The phases and the time of each timeline read and each frame go to the file
//! the environment names; the stalls are in the session log's `.frames.jsonl`.
//! `RPP_TIMELINE_LOAD_NOTES` sets the sixteenths per track (the size of the project), and
//! `RPP_TIMELINE_LOAD_SAVE` names a file in the projects directory to save the imported
//! project to and open again after the phases. `RPP_TIMELINE_LOAD_PANE` adds one more pane
//! for all the phases: `signal-graph` (Signal Flow), `raw` (the reference pane with the
//! raw timeline opened) or `track-overview` (Track Overview, zoomed out to the whole song for
//! the last phase).
use super::harness::{DEFAULT, Harness};
use crate::{
    control::{Control, INIT},
    e2e_script::Script,
    extension::{EVENT_LIST, SIGNAL_GRAPH, STEP_SEQUENCER, TRACK_OVERVIEW},
    log::Log,
};
use eframe::egui::{Event, Modifiers, PointerButton, Pos2};
use serde_json::{Value, json};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LAYOUT: &str = r#"
[root]
row = [
  { width = 1, view = "editor" },
  { width = 2, view = "main" },
  { width = 2, tabs = [
    { view = "builtin/event-list", instance = "events", active = true },
  ] },
  { width = 2, tabs = [
    { view = "builtin/step-sequencer", instance = "steps", active = true },
  ] },
"#;

/// The added pane `RPP_TIMELINE_LOAD_PANE` names, if any.
fn added_pane() -> Result<Option<String>, String> {
    match std::env::var("RPP_TIMELINE_LOAD_PANE") {
        Err(_) => Ok(None),
        Ok(pane) if ["signal-graph", "raw", "track-overview"].contains(&pane.as_str()) => {
            Ok(Some(pane))
        }
        Ok(pane) => Err(format!(
            "RPP_TIMELINE_LOAD_PANE={pane}: signal-graph, raw or track-overview"
        )),
    }
}

/// The layout and the enabled extensions with the added pane.
fn layout(pane: Option<&str>) -> (String, Vec<String>) {
    let mut enabled = vec![EVENT_LIST.to_owned(), STEP_SEQUENCER.to_owned()];
    let added = match pane {
        Some("signal-graph") => {
            enabled.push(SIGNAL_GRAPH.to_owned());
            format!("  {{ width = 2, view = \"{SIGNAL_GRAPH}\" }},\n")
        }
        Some("track-overview") => {
            enabled.push(TRACK_OVERVIEW.to_owned());
            format!("  {{ width = 2, view = \"{TRACK_OVERVIEW}\" }},\n")
        }
        Some(_) => "  { width = 2, view = \"reference\" },\n".to_owned(),
        None => String::new(),
    };
    (format!("{LAYOUT}{added}]\n"), enabled)
}

/// Opens the raw timeline in the reference pane.
fn open_raw(harness: &mut Harness) -> Result<(), String> {
    use eframe::egui::Shape;
    fn shows_view(shape: &Shape) -> bool {
        match shape {
            Shape::Text(text) => text.galley.text().contains("\"view\""),
            Shape::Vec(shapes) => shapes.iter().any(shows_view),
            _ => false,
        }
    }
    harness.click_text(crate::i18n::t("m042"), PointerButton::Primary)?;
    if harness.shapes().iter().any(|s| shows_view(&s.shape)) {
        Ok(())
    } else {
        Err("The raw timeline is not drawn after its header is clicked".into())
    }
}

/// Right clicks on both zoom bars of the Track Overview, the rightmost pane, until the whole
/// song is in it. The step sequencer's bar to its left is also named `zoom`.
fn zoom_out(harness: &mut Harness) -> Result<(), String> {
    for _ in 0..16 {
        for bar in 0..2 {
            let mut bars = harness.text_rects("zoom");
            bars.sort_by(|a, b| b.center().x.total_cmp(&a.center().x));
            bars.truncate(2);
            bars.sort_by(|a, b| a.top().total_cmp(&b.top()));
            let at = bars.get(bar).ok_or("No zoom bars of the Track Overview")?;
            harness.click(at.center(), PointerButton::Secondary);
        }
    }
    Ok(())
}

fn epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

fn control(harness: &mut Harness) -> Result<&mut Control, String> {
    harness.editor.control.as_mut().ok_or("no engine".into())
}

/// The ms of each periodic timeline read and of each frame's UI.
#[derive(Default)]
struct Times {
    reads: Vec<f64>,
    frames: Vec<f64>,
}

/// Frames for `ms` as `App::ui` runs them.
fn frames(harness: &mut Harness, ms: u64, times: &mut Times) -> Result<(), String> {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        crate::frame_monitor::beat();
        let app = control(harness)?;
        app.pump_cli_messages()?;
        app.poll()?;
        if harness.editor.last_observation.elapsed() >= Duration::from_millis(100) {
            if let Ok(observation) = control(harness)?.observe("probe periodic") {
                harness.editor.record_load(&observation);
            }
            let ms = ms_of(|| harness.editor.refresh_timeline());
            times.reads.push(ms);
            harness.editor.last_observation = Instant::now();
        }
        let ms = ms_of(|| harness.frame(DEFAULT, vec![]));
        times.frames.push(ms);
        std::thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}

/// One frame with `events`, beating as each frame of `App::ui` does.
fn frame(harness: &mut Harness, events: Vec<Event>) {
    crate::frame_monitor::beat();
    harness.frame(DEFAULT, events);
}

/// The ms of the frame that handles the key.
fn press(harness: &mut Harness, text: &str) -> f64 {
    let event = |pressed| crate::keybinds::key_event(text, pressed).expect("a bound key");
    let mut down = vec![event(true)];
    if text == "Space" {
        down.push(Event::Text(" ".into()));
    }
    let ms = ms_of(|| frame(harness, down));
    frame(harness, vec![event(false)]);
    ms
}

fn click(harness: &mut Harness, at: Pos2) {
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(harness, vec![Event::PointerMoved(at)]);
    frame(harness, vec![button(true)]);
    frame(harness, vec![button(false)]);
}

struct Phases {
    list: Vec<Value>,
}

impl Phases {
    fn run(
        &mut self,
        name: &str,
        harness: &mut Harness,
        body: impl FnOnce(&mut Harness, &mut Times) -> Result<Value, String>,
    ) -> Result<(), String> {
        let start = epoch_ms();
        let mut times = Times::default();
        let detail = body(harness, &mut times)?;
        let end = epoch_ms();
        let reads = times.reads;
        let mut sorted = reads.clone();
        sorted.sort_by(f64::total_cmp);
        let at = |q: f64| {
            sorted
                .get(((sorted.len() as f64 - 1.0) * q) as usize)
                .copied()
        };
        self.list
            .push(json!({"name": name, "startMs": start, "endMs": end,
            "reads": reads.len(), "readMsMedian": at(0.5), "readMsMax": at(1.0),
            "readMsTotal": reads.iter().sum::<f64>(), "frames": times.frames.len(),
            "frameMsMean": times.frames.iter().sum::<f64>() / times.frames.len().max(1) as f64,
            "frameMsMedian": median(times.frames), "detail": detail}));
        Ok(())
    }
}

fn events_of(harness: &mut Harness, script: &Script, track: &str) -> Result<Value, String> {
    let code = script.call("event count", &json!({"trackId": track}))?;
    let out = control(harness)?.eval(&code, "probe: event count")?;
    Ok(serde_json::from_str(&out).unwrap_or(Value::String(out)))
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(f64::NAN)
}

fn ms_of(f: impl FnOnce()) -> f64 {
    let started = Instant::now();
    f();
    started.elapsed().as_secs_f64() * 1000.0
}

/// `code`'s value as the JS runtime builds and stringifies it: `{ms, bytes}`.
fn js_cost(harness: &mut Harness, code: &str) -> Result<Value, String> {
    let wrapped = format!(
        "(() => {{ const t0 = Date.now(); const text = JSON.stringify({code}\n); \
         return {{ms: Date.now() - t0, bytes: text.length}}; }})()"
    );
    let out = control(harness)?.eval(&wrapped, "probe: js cost")?;
    serde_json::from_str(&out).map_err(|e| format!("{out}: {e}"))
}

/// What one periodic timeline read carries and where its time goes, for 5 reads.
fn breakdown(harness: &mut Harness) -> Result<Value, String> {
    let (mut reads, mut projections, mut clones, mut parses) = (vec![], vec![], vec![], vec![]);
    let (mut view_parses, mut view_clones, mut midi_clones, mut drops) =
        (vec![], vec![], vec![], vec![]);
    let mut snapshot = None;
    for _ in 0..5 {
        let started = Instant::now();
        let next = control(harness)?.read_snapshot(false)?;
        reads.push(started.elapsed().as_secs_f64() * 1000.0);
        let old = snapshot.replace(next);
        drops.push(ms_of(|| drop(old)));
        let snapshot = snapshot.as_ref().unwrap();
        projections.push(ms_of(|| {
            std::hint::black_box(snapshot.project());
        }));
        clones.push(ms_of(|| drop(std::hint::black_box(snapshot.clone()))));
        let text = snapshot.light.to_string();
        parses.push(ms_of(|| {
            std::hint::black_box(serde_json::from_str::<Value>(&text).ok());
        }));
        let joined = snapshot.to_value();
        let view_text = joined["view"].to_string();
        view_parses.push(ms_of(|| {
            std::hint::black_box(serde_json::from_str::<Value>(&view_text).ok());
        }));
        let mut view = Value::Null;
        view_clones.push(ms_of(|| view = joined["view"].clone()));
        drop(view);
        let mut copy = Default::default();
        midi_clones.push(ms_of(|| copy = snapshot.heavy.clips.clone()));
        drop(copy);
    }
    let snapshot = snapshot.ok_or("no timeline read")?;
    let rest = snapshot.light.to_string().len();
    let joined = snapshot.to_value();
    let view = joined["view"].to_string().len();
    let midi: usize = (snapshot.heavy.clips.values())
        .map(|clip| clip.midi.to_string().len())
        .sum();
    let read_js = js_cost(harness, crate::control::TIMELINE_READ.text()?)?;
    let midi_js = format!("{}(null)", crate::control::TIMELINE_MIDI.text()?.trim_end());
    let midi_js = js_cost(harness, &midi_js)?;
    Ok(
        json!({"bytes": {"total": rest + view + midi, "view": view, "midi": midi,
        "rest": rest},
        "readMsMedian": median(reads), "projectMsMedian": median(projections),
        "cloneDropMsMedian": median(clones), "parseSnapshotMsMedian": median(parses),
        "parseViewMsMedian": median(view_parses), "cloneViewMsMedian": median(view_clones),
        "cloneMidiMsMedian": median(midi_clones), "dropSnapshotMsMedian": median(drops),
        "timelineReadJs": read_js, "timelineMidiJs": midi_js}),
    )
}

fn measure(harness: &mut Harness, script: &Script, phases: &mut Phases) -> Result<(), String> {
    let notes = match std::env::var("RPP_TIMELINE_LOAD_NOTES") {
        Ok(notes) => notes.parse::<u64>().map_err(|e| format!("{notes}: {e}"))?,
        Err(_) => 1500,
    };
    let tracks = 16;
    let code = script.call("import tracks", &json!({"tracks": tracks, "notes": notes}))?;
    let started = Instant::now();
    control(harness)?.run(&code)?;
    let out = control(harness)?.eval(script.cell("imported")?, "probe: imported")?;
    let imported: Value = serde_json::from_str(&out).map_err(|e| format!("{out}: {e}"))?;
    let import_ms = started.elapsed().as_millis();
    let track = imported["ids"][0]
        .as_str()
        .ok_or("no imported track")?
        .to_owned();
    let saved = match std::env::var("RPP_TIMELINE_LOAD_SAVE") {
        Ok(name) => {
            let code = script.call("save project", &json!({"name": name}))?;
            Some(control(harness)?.eval(&code, "probe: save project")?)
        }
        Err(_) => None,
    };
    let mut times = Times::default();
    frames(harness, 2000, &mut times)?;
    if added_pane()?.as_deref() == Some("raw") {
        open_raw(harness)?;
    }
    let snapshot_bytes = harness
        .editor
        .timeline
        .as_ref()
        .map(|t| t.to_value().to_string().len());
    phases.list.push(
        json!({"name": "imported", "tracks": tracks, "notesPerTrack": notes,
        "events": imported["events"], "importMs": import_ms, "snapshotBytes": snapshot_bytes,
        "saved": saved,
        "breakdown": breakdown(harness)?}),
    );

    phases.run("a-stopped", harness, |h, times| {
        frames(h, 10_000, times)?;
        Ok(Value::Null)
    })?;
    phases.run("b-loop", harness, |h, times| {
        control(h)?.run(&script.call("play loop", &json!({"seconds": 8}))?)?;
        frames(h, 10_000, times)?;
        control(h)?.run(&script.call("stop transport", &json!({}))?)?;
        Ok(Value::Null)
    })?;
    frames(harness, 1000, &mut times)?;
    phases.run("c-edit", harness, |h, times| {
        control(h)?.run(&script.call("open panes", &json!({"trackId": track}))?)?;
        let opened = Instant::now();
        frames(h, 1500, times)?;
        let rows = crate::gui::clip_panes::event_list_regression::text_rects(h, "1:1:0");
        // How long after opening the first row is drawn, when it is not within 1.5 s.
        let mut rows_ms = None;
        while opened.elapsed() < Duration::from_secs(6) {
            if !crate::gui::clip_panes::event_list_regression::text_rects(h, "1:1:0").is_empty() {
                rows_ms = Some(opened.elapsed().as_millis());
                break;
            }
            frames(h, 100, times)?;
        }
        let before = events_of(h, script, &track)?;
        let mut edits = vec![];
        for _ in 0..5 {
            let row = crate::gui::clip_panes::event_list_regression::text_rects(h, "1:1:0");
            let row_found = !row.is_empty();
            if let Some(row) = row.first() {
                click(h, row.center());
            }
            let delete_ms = press(h, "d");
            frames(h, 700, times)?;
            let meas = h.text("meas. 1");
            if let Some(meas) = meas {
                click(h, meas.center());
            }
            let step_ms = press(h, "Space");
            frames(h, 700, times)?;
            edits.push(json!({"eventRow": row_found, "stepToolbar": meas.is_some(),
                "deleteMs": delete_ms, "stepMs": step_ms}));
        }
        let after = events_of(h, script, &track)?;
        Ok(
            json!({"rowsAtStart": rows.len(), "rowsMs": rows_ms, "eventsBefore": before, "eventsAfter": after,
            "edits": edits}),
        )
    })?;
    phases.run("d-loop-whole", harness, |h, times| {
        if added_pane()?.as_deref() == Some("track-overview") {
            zoom_out(h)?;
        }
        control(h)?.run(&script.call("play loop", &json!({"seconds": 8}))?)?;
        frames(h, 10_000, times)?;
        control(h)?.run(&script.call("stop transport", &json!({}))?)?;
        Ok(Value::Null)
    })?;
    if let Ok(name) = std::env::var("RPP_TIMELINE_LOAD_SAVE") {
        let directory = crate::resources::user_directory()?.join("projects");
        let path = directory.join(name).to_string_lossy().replace('\\', "/");
        let code = script.call("reload project", &json!({"path": path}))?;
        let events = control(harness)?.eval(&code, "probe: reload project")?;
        phases
            .list
            .push(json!({"name": "reloaded", "path": path, "events": events}));
    }
    Ok(())
}

#[test]
#[ignore = "Set RPP_TIMELINE_LOAD_OUT to a file for the phases before running"]
fn timeline_load_stalls() -> Result<(), String> {
    let out = std::env::var("RPP_TIMELINE_LOAD_OUT").map_err(|err| err.to_string())?;
    let script = Script::load("timeline-load", true)?;
    crate::surge_home::prepare();
    let log = Log::new()?;
    let log_path = log.path.clone();
    let _frames = crate::frame_monitor::start(&log.path);
    let mut app = Control::open(log, INIT, true)?;
    let until = Instant::now() + Duration::from_secs(30);
    while !app.ready {
        if Instant::now() >= until {
            return Err("The engine did not become ready".into());
        }
        crate::frame_monitor::beat();
        app.pump_cli_messages()?;
        app.poll()?;
        std::thread::sleep(Duration::from_millis(10));
    }
    app.run(&script.lib)?;
    let pane = added_pane()?;
    let (text, enabled) = layout(pane.as_deref());
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let mut phases = Phases { list: vec![] };
    let result = super::file::read(&text, &enabled).and_then(|layout| {
        harness.editor.layout = layout;
        harness.settle(DEFAULT);
        measure(&mut harness, &script, &mut phases)
    });
    crate::script_ui::enable(false);
    let report = json!({"log": log_path, "pane": pane, "ok": result.is_ok(), "error": result.as_ref().err(),
        "phases": phases.list});
    std::fs::write(&out, report.to_string()).map_err(|e| e.to_string())?;
    let mut app = harness.editor.control.take().ok_or("no engine")?;
    result.and(app.close())
}
