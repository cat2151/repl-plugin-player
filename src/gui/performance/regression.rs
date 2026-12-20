//! `--e2e track-load`: with two tracks playing, the Execution pane has no load bar until the
//! settings turn them on; then the heavy track's is the longer one, it shrinks within a
//! second of removing the track's effects, and turning the setting off takes the bars away.
//! How heavy the tracks are is in the cells of `tests/e2e/track-load.js`.
use super::{drawn, meters::RED};
use crate::{
    control::Control,
    e2e_script::Script,
    gui::{
        clip_panes::track_label,
        dock::{
            e2e_engine::{call, control},
            harness::{DEFAULT, Harness},
        },
        settings::Settings,
    },
};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

const OBSERVE: Duration = Duration::from_millis(100);

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let mut harness = Harness::new();
    harness.editor.control = Some(app);
    let directory = std::env::temp_dir().join(format!("rpp-track-load-e2e-{}", std::process::id()));
    harness.editor.settings = Settings::new(
        Ok(directory.join("status.json")),
        Ok(directory.join("config.toml")),
    );
    let result = check(&mut harness, script, &directory.join("status.json"));
    let _ = std::fs::remove_dir_all(&directory);
    (harness.editor.control.take().unwrap(), result)
}

/// Runs frames with the engine as `App::ui` does until the next observation is drawn.
fn observed(harness: &mut Harness) -> Result<Value, String> {
    loop {
        crate::frame_monitor::beat();
        let app = control(harness)?;
        app.pump_cli_messages()?;
        app.poll()?;
        if harness.editor.last_observation.elapsed() >= OBSERVE {
            let observation = control(harness)?.observe("E2E: periodic")?;
            harness.editor.record_load(&observation);
            harness.editor.refresh_timeline();
            harness.editor.last_observation = Instant::now();
            harness.frame(DEFAULT, vec![]);
            return Ok(observation);
        }
        harness.frame(DEFAULT, vec![]);
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// A bar's length as a percentage of the buffer length, and whether it has red.
fn length(harness: &Harness, name: &str) -> Result<(i32, bool), String> {
    let shares = drawn::shares(&drawn::parts(harness, name)?);
    let red = shares.iter().any(|(color, _)| *color == RED);
    Ok((shares.iter().map(|(_, share)| share).sum(), red))
}

fn median(lengths: &[(i32, bool)]) -> i32 {
    let mut lengths: Vec<_> = lengths.iter().map(|(length, _)| *length).collect();
    lengths.sort_unstable();
    lengths[lengths.len() / 2]
}

/// Observes for a second, during which no bar and no row of one may be drawn.
fn no_bars(harness: &mut Harness, when: &str) -> Result<f64, String> {
    let mut peak = 0.0_f64;
    for _ in 0..10 {
        let observation = observed(harness)?;
        peak = peak.max(observation["peak"].as_f64().unwrap_or(0.0));
        if harness.editor.timeline.is_none() {
            return Err(format!("{when}: no timeline to draw rows from"));
        }
        let row = drawn::row(harness, "Master")?;
        if row.is_some() || !drawn::bars(harness).is_empty() {
            return Err(format!("{when}: a load bar is drawn"));
        }
    }
    Ok(peak)
}

fn check(harness: &mut Harness, script: &Script, status: &Path) -> Result<(), String> {
    // The engine is ready, as `App::ui` finds it after startup.
    harness.editor.startup.update(true, false);
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    let tracks = control(harness)?.eval(script.cell("tracks")?, "E2E: tracks")?;
    let tracks: Value = serde_json::from_str(&tracks).map_err(|e| format!("{tracks}: {e}"))?;
    let name = |key: &str| {
        (tracks[key]["track"].as_f64())
            .map(|track| track_label(track as usize))
            .ok_or(format!("No {key} track: {tracks}"))
    };
    let (light, heavy) = (name("light")?, name("heavy")?);
    call(harness, script, "play", &tracks)?;

    let peak = no_bars(harness, "Before the setting is on")?;
    if peak <= 0.0 {
        return Err("The tracks do not sound".into());
    }

    drawn::choose(harness, "settings_on")?;
    if !crate::status::track_load(status).0 {
        return Err("The setting was not saved".into());
    }
    // The first observation after the setting is only a start; the window then fills.
    for _ in 0..5 {
        observed(harness)?;
    }
    let (mut lights, mut heavies) = (vec![], vec![]);
    for _ in 0..20 {
        observed(harness)?;
        lights.push(length(harness, &light)?);
        heavies.push(length(harness, &heavy)?);
    }
    let loaded = median(&heavies);
    let shown = json!({"light": lights, "heavy": heavies});
    if loaded <= median(&lights) {
        return Err(format!("The heavy track's bar is not longer: {shown}"));
    }

    let removed = call(harness, script, "remove effects", &tracks["heavy"])?;
    let since = Instant::now();
    let shrunk = loop {
        observed(harness)?;
        let now = length(harness, &heavy)?.0;
        if now < loaded / 2 {
            break json!({"length": now, "ms": since.elapsed().as_millis() as u64});
        }
        if since.elapsed() >= Duration::from_secs(1) {
            return Err(format!(
                "A second after removing {removed} effects the bar is {now}, was {loaded}"
            ));
        }
    };

    drawn::choose(harness, "settings_off")?;
    no_bars(harness, "After the setting is off")?;
    control(harness)?.log.event(
        "track_load_verified",
        json!({"peak": peak, "shown": shown, "removed": removed, "shrunk": shrunk}),
    )
}
