//! Playback and its loop started from the event list's rows of the imported track: `l` and
//! `Ctrl+ArrowDown` play the landing measure to its end, `Space` plays from the cursor, again from there while playing, `Shift+Space` stops and clears the
//! loop, `s` selects rows, `a` loops their measures and `Shift+A` clears the loop; the focused
//! editor takes `Space` as text.
use super::keys::{cursor, press, At};
use super::playing::{marks, numbers, painted};
use super::{INSTANCE, NAME, ROWS};
use crate::e2e_script::Script;
use crate::gui::dock::harness::{Harness, DEFAULT};
use eframe::egui::{self, Color32, PointerButton};
use serde_json::Value;
use std::time::{Duration, Instant};

/// The color laid over the selected rows, as cat-smf-editor's.
const SELECTED: Color32 = Color32::from_rgba_unmultiplied_const(102, 217, 239, 45);
/// Rows of the imported track (see `keys.rs`): C4 and E4's note-ons, G4 at `3:1:0`
/// (3.5 s at 120 BPM) and A4 at `3:2:0` (4 s). Measure 1 (4/4) is 0 to 2 s and measure 3
/// (3/4) 3.5 to 5 s.
const C4: usize = 2;
const E4: usize = 6;
const G4: usize = 10;
const A4: usize = 12;
/// How far playback may get past where it started before it is first read.
const SLACK: f64 = 0.45;

/// The transport as `uapmd.timeline.getState()` gives it, in seconds.
#[derive(Debug)]
struct Transport {
    playing: bool,
    playhead: f64,
    looping: Option<(f64, f64)>,
}

/// Returns the steps checked.
pub(super) fn check(harness: &mut Harness, script: &Script, listed: &str) -> Result<usize, String> {
    let control = harness.editor.control.as_mut().unwrap();
    control.run(script.cell("play from rows")?)?;
    let key = (NAME.to_owned(), Some(INSTANCE.to_owned()));
    wait(
        harness,
        script,
        "the imported track's rows",
        |harness, _| {
            let last = numbers(harness).iter().map(|(number, _)| *number).max();
            let shown = harness.editor.clip_panes.track(&key) == Some(listed);
            shown && last == Some(ROWS) && !harness.text_rects("G4").is_empty()
        },
    )?;
    let (_, row) = *numbers(harness).first().ok_or("No row to click")?;
    harness.click(row.center(), PointerButton::Primary);
    let mut steps = 0;
    let mut keys = |harness: &mut Harness, keys: &[&str], at: usize| -> Result<(), String> {
        for key in keys {
            press(harness, key)?;
        }
        steps += 1;
        match cursor(harness, ROWS)? {
            Some(At::Row(row)) if row == at => Ok(()),
            found => Err(format!(
                "After {keys:?}: the cursor is {found:?}, not row {at}"
            )),
        }
    };

    // `Ctrl+ArrowDown`/`Ctrl+ArrowUp` play the landing measure, as `l`/`h` do.
    keys(harness, &["Home", "Ctrl+ArrowDown", "Ctrl+ArrowDown"], G4)?;
    measure(harness, script, "Ctrl+ArrowDown to G4", 3.5, 5.0)?;
    keys(harness, &["Ctrl+ArrowUp", "Ctrl+ArrowUp"], 0)?;
    measure(harness, script, "Ctrl+ArrowUp to measure 1", 0.0, 2.0)?;
    keys(harness, &["Home", "l", "l"], G4)?;
    measure(harness, script, "l to G4", 3.5, 5.0)?;
    play(harness, script, "Space", 3.5, 3.5 + SLACK)?;
    // While playing, `Space` plays from the cursor again instead of stopping.
    keys(harness, &["j", "j"], A4)?;
    play(harness, script, "Space", 4.0, 4.0 + SLACK)?;
    // Back from past 4 s.
    keys(harness, &["k", "k"], G4)?;
    play(harness, script, "Space", 3.5, 3.5 + SLACK)?;
    stop(harness, script)?;

    keys(harness, &["Home", "j", "j", "s", "j", "j"], C4 + 2)?;
    let selected = selected_rows(harness);
    if selected != [C4, C4 + 1, C4 + 2] {
        return Err(format!(
            "Rows {selected:?} are selected, not {:?}",
            [C4, C4 + 1, C4 + 2]
        ));
    }
    keys(harness, &["j", "j"], E4)?;
    looped(harness, script, "a", Some((0.0, 2.0)))?;
    keys(harness, &["Escape"], E4)?;
    if !selected_rows(harness).is_empty() {
        return Err("Escape left rows selected".into());
    }
    keys(harness, &["l", "l"], G4)?;
    looped(harness, script, "a", Some((3.5, 5.0)))?;
    looped(harness, script, "Shift+A", None)?;
    looped(harness, script, "a", Some((3.5, 5.0)))?;
    looped(harness, script, "Shift+Space", None)?;

    let editor = egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    let spaces = |code: &str| code.matches(' ').count();
    let was = spaces(&harness.editor.code);
    press(harness, "Space")?;
    if spaces(&harness.editor.code) != was + 1 {
        return Err("Space with the editor focused did not reach the editor".into());
    }
    let until = Instant::now() + Duration::from_millis(300);
    while Instant::now() < until {
        if transport(harness, script)?.playing {
            return Err("Space with the editor focused started playback".into());
        }
        harness.frame(DEFAULT, vec![]);
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(steps)
}

/// Presses `key`; once playback plays, the playhead must be between `from` and `to` seconds.
/// The pane starts playback while it handles the key, so the first playing state read is
/// where it started, not where an earlier playback got to.
fn play(
    harness: &mut Harness,
    script: &Script,
    key: &str,
    from: f64,
    to: f64,
) -> Result<(), String> {
    press(harness, key)?;
    let mut first = None;
    wait(harness, script, key, |_, transport| {
        if transport.playing {
            first = Some(transport.playhead);
        }
        transport.playing
    })?;
    match first {
        Some(playhead) if (from..to).contains(&playhead) => Ok(()),
        found => Err(format!(
            "After {key}: playback is at {found:?} s, not {from} to {to} s"
        )),
    }
}

/// The measure from `start` to `end` seconds that `keys` started plays and stops by itself
/// near its end.
fn measure(
    harness: &mut Harness,
    script: &Script,
    keys: &str,
    start: f64,
    end: f64,
) -> Result<(), String> {
    let pressed = Instant::now();
    let mut first = None;
    wait(harness, script, keys, |_, transport| {
        if transport.playing {
            first = Some(transport.playhead);
        }
        transport.playing
    })?;
    if !first.is_some_and(|playhead| (start..start + SLACK).contains(&playhead)) {
        return Err(format!(
            "After {keys}: playback is at {first:?} s, not from {start} s"
        ));
    }
    let mut last = start;
    wait(harness, script, keys, |_, transport| {
        if transport.playing {
            last = transport.playhead;
        }
        !transport.playing
    })?;
    let played = pressed.elapsed().as_secs_f64();
    let length = end - start;
    if last < end - 0.3 || !(length - 0.2..length + SLACK).contains(&played) {
        return Err(format!(
            "After {keys}: playback stopped at {last} s after {played} s, not at {end} s"
        ));
    }
    Ok(())
}

/// Stops with `Shift+Space` once the pane shows the playing row, as it knows it plays.
fn stop(harness: &mut Harness, script: &Script) -> Result<(), String> {
    wait(harness, script, "the playing mark", |harness, _| {
        !marks(harness).is_empty()
    })?;
    press(harness, "Shift+Space")?;
    wait(
        harness,
        script,
        "Shift+Space stopping playback",
        |harness, transport| !transport.playing && marks(harness).is_empty(),
    )
}

/// Presses `key` and waits for the loop to be `expected` seconds.
fn looped(
    harness: &mut Harness,
    script: &Script,
    key: &str,
    expected: Option<(f64, f64)>,
) -> Result<(), String> {
    press(harness, key)?;
    let near = |a: f64, b: f64| (a - b).abs() < 0.001;
    wait(harness, script, key, |_, transport| {
        match (transport.looping, expected) {
            (Some((start, end)), Some((from, to))) => near(start, from) && near(end, to),
            (found, expected) => found.is_none() && expected.is_none(),
        }
    })
}

/// The rows the selection lies over, from 0.
fn selected_rows(harness: &Harness) -> Vec<usize> {
    let rows = numbers(harness);
    let over = painted(harness, SELECTED);
    let mut found: Vec<_> = (rows.iter())
        .filter(|(_, number)| over.iter().any(|rect| rect.contains(number.center())))
        .map(|(row, _)| row - 1)
        .collect();
    found.sort_unstable();
    found
}

fn transport(harness: &mut Harness, script: &Script) -> Result<Transport, String> {
    let control = harness.editor.control.as_mut().unwrap();
    let text = control.eval(script.cell("transport")?, "E2E: event list transport")?;
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("{text}: {e}"))?;
    let rate = value["rate"].as_f64().ok_or(format!("No rate in {text}"))?;
    let state = &value["state"];
    let seconds = |name: &str| state[name].as_f64().map(|samples| samples / rate);
    let looping = match state["loopEnabled"].as_bool() {
        Some(true) => seconds("loopStartSamples").zip(seconds("loopEndSamples")),
        _ => None,
    };
    Ok(Transport {
        playing: state["isPlaying"]
            .as_bool()
            .ok_or(format!("No isPlaying in {text}"))?,
        playhead: seconds("playheadSamples").ok_or(format!("No playhead in {text}"))?,
        looping,
    })
}

/// Reads the timeline again and draws a frame every 20 ms until `done`, for at most four
/// seconds.
fn wait(
    harness: &mut Harness,
    script: &Script,
    what: &str,
    mut done: impl FnMut(&Harness, &Transport) -> bool,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let transport = transport(harness, script)?;
        if done(harness, &transport) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("After {what}: {transport:?}"));
        }
        harness.editor.refresh_timeline();
        harness.frame(DEFAULT, vec![]);
        crate::frame_monitor::beat();
        std::thread::sleep(Duration::from_millis(20));
    }
}
