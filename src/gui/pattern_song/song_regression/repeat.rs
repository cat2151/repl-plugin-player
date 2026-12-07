//! The A-B repeat on the Song's measure numbers, with placements over measures 1 to 4: a left
//! drag from 2 to 3 plays from measure 2 and loops measures 2 and 3, the playhead turning
//! back in them; `■` then `▶` plays from measure 2; a right click on 4 moves the end there; a tempo
//! change keeps the measures; a left click loops the whole Song again and it plays on.
use super::{cell, drop_on, lanes, listen, press_play, song_cell, transport, trash_placement};
use crate::e2e_script::Script;
use crate::gui::dock::harness::Harness;
use eframe::egui::{PointerButton, Pos2};
use serde_json::Value;
use std::time::{Duration, Instant};

/// How long the playhead is watched staying in the range: past its turn back to measure 2,
/// 4 s after it started there at the case's tempo of 120.
const WATCH: Duration = Duration::from_secs(5);
/// How far the playhead may read past the loop's end: one audio block or so.
const SLACK: f64 = 4096.0;

/// The timeline's loop and playhead, in samples.
struct Loop {
    playing: bool,
    start: f64,
    end: f64,
    playhead: f64,
}

/// Leaves the Song as it found it: `first` alone at measure 1 of lane 1, auditioned, and no
/// range repeated.
pub(super) fn check(
    harness: &mut Harness,
    script: &Script,
    first: u64,
    second: u64,
) -> Result<(), String> {
    let fourth = song_cell(harness, 1, 4)?;
    let placed = harness
        .editor
        .pattern_song
        .state
        .collection
        .placements
        .len();
    if drop_on(harness, second, fourth)? != placed + 1 {
        return Err("A drop on measure 4 of lane 1 placed nothing".into());
    }
    harness.drag(number(harness, 2)?, number(harness, 3)?);
    expect_range(harness, Some((2, 3)))?;
    let set = state(harness, script)?;
    expect_loop(&set, measures(harness, script, 1, 3)?, "A drag from 2 to 3")?;
    if !set.playing {
        return Err("A drag from 2 to 3 did not play".into());
    }
    stays_in(harness, script, &set)?;

    let stop = transport::shown(harness, "■")?;
    harness.click(stop.center(), PointerButton::Primary);
    press_play(harness)?;
    let again = state(harness, script)?;
    let (measure_2, measure_3) = measures(harness, script, 1, 2)?;
    if !(measure_2 - SLACK..measure_3).contains(&again.playhead) {
        return Err(format!(
            "▶ with measures 2 to 3 repeated started at sample {}, not in measure 2 ({measure_2}..{measure_3})",
            again.playhead
        ));
    }

    harness.click(number(harness, 4)?, PointerButton::Secondary);
    expect_range(harness, Some((2, 4)))?;
    let moved = state(harness, script)?;
    expect_loop(
        &moved,
        measures(harness, script, 1, 4)?,
        "A right click on 4",
    )?;

    let tempo = cell(harness, script, "tempo 150")?;
    harness.editor.refresh_timeline();
    expect_range(harness, Some((2, 4)))?;
    let faster = state(harness, script)?;
    let expected = measures(harness, script, 1, 4)?;
    let restored = cell(harness, script, "tempo 120");
    harness.editor.refresh_timeline();
    restored?;
    expect_loop(&faster, expected, &format!("At tempo {tempo}"))?;

    harness.click(number(harness, 6)?, PointerButton::Primary);
    expect_range(harness, None)?;
    let whole = state(harness, script)?;
    expect_loop(&whole, measures(harness, script, 0, 4)?, "A left click")?;
    listen(harness, 500)?;
    let on = state(harness, script)?;
    if !on.playing || on.playhead <= whole.playhead {
        return Err(format!(
            "After a left click on the measure numbers the playhead went from {} to {}",
            whole.playhead, on.playhead
        ));
    }

    trash_placement(harness, song_cell(harness, 1, 4)?)?;
    harness.click_text(&format!("Pattern {first}"), PointerButton::Primary)
}

/// On the drawn number of `measure` above lane 1.
fn number(harness: &Harness, measure: u32) -> Result<Pos2, String> {
    let lane = lanes::lane_name(harness, 1)?;
    lanes::measure_number(harness, &lane, measure).map(|r| r.center())
}

fn expect_range(harness: &Harness, range: Option<(u32, u32)>) -> Result<(), String> {
    let repeat = harness.editor.pattern_song.state.repeat;
    (repeat == range)
        .then_some(())
        .ok_or(format!("The Song repeats {repeat:?}, not {range:?}"))
}

fn state(harness: &mut Harness, script: &Script) -> Result<Loop, String> {
    let value = cell(harness, script, "loop state")?;
    let number = |key: &str| (value[key].as_f64()).ok_or(format!("No {key} in {value}"));
    if value["loopEnabled"] != true {
        return Err(format!("No loop: {value}"));
    }
    Ok(Loop {
        playing: value["isPlaying"] == true,
        start: number("loopStartSamples")?,
        end: number("loopEndSamples")?,
        playhead: number("playheadSamples")?,
    })
}

/// The samples where the measures after `from` and after `to` start, at the timeline's tempo.
fn measures(
    harness: &mut Harness,
    script: &Script,
    from: u32,
    to: u32,
) -> Result<(f64, f64), String> {
    let value: Value = cell(harness, script, "loop state")?;
    let (Some(tempo), Some(rate)) = (value["tempo"].as_f64(), value["rate"].as_f64()) else {
        return Err(format!("No tempo or rate in {value}"));
    };
    let at = |m: u32| {
        pattern_song::samples(u64::from(m) * pattern_song::MEASURE_TICKS, tempo, rate) as f64
    };
    Ok((at(from), at(to)))
}

fn expect_loop(found: &Loop, (start, end): (f64, f64), after: &str) -> Result<(), String> {
    let near = |a: f64, b: f64| (a - b).abs() <= 1.0;
    if near(found.start, start) && near(found.end, end) {
        return Ok(());
    }
    Err(format!(
        "{after}, the loop is {}..{}, not {start}..{end}",
        found.start, found.end
    ))
}

/// The playhead stays in the loop of `set` for [`WATCH`].
fn stays_in(harness: &mut Harness, script: &Script, set: &Loop) -> Result<(), String> {
    let until = Instant::now() + WATCH;
    let mut seen = Vec::new();
    while Instant::now() < until {
        listen(harness, 100)?;
        let now = state(harness, script)?;
        seen.push(now.playhead);
        if !(set.start - SLACK..set.end + SLACK).contains(&now.playhead) {
            return Err(format!(
                "The playhead left the loop {}..{}: {seen:?}",
                set.start, set.end
            ));
        }
    }
    let wrapped = seen.windows(2).any(|w| w[1] < w[0]);
    wrapped.then_some(()).ok_or(format!(
        "The playhead did not turn back in {WATCH:?}: {seen:?}"
    ))
}
