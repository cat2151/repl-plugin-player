//! A `builtin/track-overview` pane on the song of `tests/e2e/track-overview.js`, clicked the
//! way a user does. Past the song's end, in the name column and in the repeat row a click
//! does nothing, nor does the minimap while stopped. A click in a row plays every track from
//! the start of the clicked measure, stopped or playing, which the first note at track 0's
//! instrument tells; the minimap moves playback while it plays. The loop stays and playback
//! goes on through its end. The playhead's line is where the timeline plays, in the middle of
//! the view while it follows, and it stays put once the wheel moves the view. Last, the song
//! changes under the open pane ([`changes`]).
mod changes;
pub(super) mod reading;

use crate::gui::dock::{
    Pane, file,
    harness::{DEFAULT, Harness},
};
use crate::{control::Control, e2e_script::Script};
use eframe::egui::{self, Event, Modifiers, PointerButton, pos2, vec2};
use reading::{Shown, Transport, wait};
use std::time::{Duration, Instant};

const NAME: &str = crate::extension::TRACK_OVERVIEW;
const INSTANCE: &str = "overview";
/// The song: eight measures of 4/4 at 120 BPM, looping from 0 to 16 s.
const END: f64 = 32.0;
const LOOP: (f64, f64) = (0.0, 16.0);
/// How far playback may get past where it started before it is first read, in seconds.
const SLACK: f64 = 0.45;
/// How long a click that does nothing is watched.
const QUIET: Duration = Duration::from_millis(400);

const LAYOUT: &str = r#"
[root]
row = [
  { width = 1, tabs = [
    { view = "editor", active = true },
    { view = "main" },
  ] },
  { width = 2, view = "builtin/track-overview", instance = "overview" },
]
"#;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [NAME.to_owned()];
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let result = file::read(LAYOUT, &enabled).and_then(|layout| {
        harness.editor.layout = layout;
        check(&mut harness, script)
    });
    crate::script_ui::enable(false);
    (harness.editor.control.take().unwrap(), result)
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let control = harness.editor.control.as_mut().unwrap();
    control.run(&script.lib)?;
    control.run(script.cell("prepare song")?)?;
    let heads = control.eval(script.cell("measure heads")?, "E2E: measure heads")?;
    // A cell gives a number as `60.0`.
    let heads: Vec<f64> = serde_json::from_str(&heads).map_err(|e| format!("{heads}: {e}"))?;
    let heads: Vec<u8> = heads.into_iter().map(|pitch| pitch as u8).collect();
    if heads.len() != 8 {
        return Err(format!("The melody's measures start with {heads:?}"));
    }
    harness.settle(DEFAULT);
    let pane = Pane::ExtensionInstance {
        name: NAME.into(),
        id: INSTANCE.into(),
    };
    if !harness.in_tree(&pane) {
        return Err("The Track Overview is absent from the dock".into());
    }
    wait(harness, script, "the song's rows", |harness, _| {
        Shown::read(harness).is_ok_and(|shown| shown.rows.len() == 3)
    })?;
    // Zoomed out until the whole song is in the view.
    for _ in 0..5 {
        let top = Shown::read(harness)?.top_bar;
        harness.click(top.center(), PointerButton::Secondary);
    }
    let shown = Shown::read(harness)?;
    if shown.x(END + 0.5) >= shown.view.right() {
        return Err(format!("The song does not fit the view: {shown:?}"));
    }
    harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .run(script.cell("start trace")?)?;

    // Nothing plays from the name column, the repeat row, past the end or the minimap.
    let row = shown.rows[0];
    let ground = shown.minimap;
    for (what, at) in [
        ("the name column", pos2(shown.view.left() - 60.0, row)),
        (
            "the repeat row",
            pos2(shown.view.center().x, shown.view.top() - 14.0),
        ),
        ("past the end", pos2(shown.x(END + 0.5), row)),
        ("the stopped minimap", ground.center()),
    ] {
        harness.click(at, PointerButton::Primary);
        quiet(harness, script, what)?;
    }

    // Stopped, the middle of measure 5 plays from its start.
    let notes = reading::notes(harness, script)?.len();
    harness.click(pos2(shown.x(17.5), shown.rows[1]), PointerButton::Primary);
    first_note(harness, script, "measure 5, stopped", notes, heads[4])?;
    // Playing, measure 3 from between two notes.
    let notes = between_notes(harness, script)?;
    harness.click(pos2(shown.x(9.0), shown.rows[2]), PointerButton::Primary);
    first_note(harness, script, "measure 3, playing", notes, heads[2])?;
    let line = playhead_line(harness, script)?;

    // The minimap moves playback while it plays.
    let at = pos2(
        ground.left() + ground.width() * 20.5 / END as f32,
        ground.center().y,
    );
    harness.click(at, PointerButton::Primary);
    let moved = Transport::read(harness, script)?;
    let from = 20.5 / 2.0;
    if !moved.playing || !(from - 0.1..from + SLACK).contains(&moved.playhead) {
        return Err(format!(
            "After the minimap's click: {moved:?}, not {from} s"
        ));
    }

    // From measure 8 through the loop's end and on from the start.
    let notes = between_notes(harness, script)?;
    harness.click(pos2(shown.x(29.0), shown.rows[0]), PointerButton::Primary);
    first_note(harness, script, "measure 8, playing", notes, heads[7])?;
    let deadline = Instant::now() + Duration::from_secs(6);
    let wrapped = loop {
        let heard = reading::notes(harness, script)?;
        let transport = Transport::read(harness, script)?;
        if !transport.playing || !transport.loops(LOOP) {
            return Err(format!("Through the loop's end: {transport:?}"));
        }
        if heard[notes..].contains(&heads[0]) {
            break heard[notes..].to_vec();
        }
        if Instant::now() >= deadline {
            return Err(format!("No measure 1 after measure 8: {heard:?}"));
        }
        reading::frame(harness);
    };
    let follow = follows(harness, script)?;
    harness
        .editor
        .control
        .as_mut()
        .unwrap()
        .run(script.cell("stop playing")?)?;
    let changed = changes::check(harness, script)?;
    harness.editor.control.as_mut().unwrap().log.event(
        "track_overview_verified",
        serde_json::json!({
            "heads": heads,
            "line_against_timeline_beats": line,
            "through_the_loop": wrapped,
            "followed_px_from_middle": follow,
            "changes": changed,
        }),
    )
}

/// Nothing plays for [`QUIET`] after the click on `what`.
fn quiet(harness: &mut Harness, script: &Script, what: &str) -> Result<(), String> {
    let until = Instant::now() + QUIET;
    while Instant::now() < until {
        let transport = Transport::read(harness, script)?;
        if transport.playing || transport.playhead > 0.01 || !transport.loops(LOOP) {
            return Err(format!("After a click on {what}: {transport:?}"));
        }
        reading::frame(harness);
    }
    match reading::notes(harness, script)?[..] {
        [] => Ok(()),
        ref heard => Err(format!("After a click on {what}: {heard:?} heard")),
    }
}

/// The number of notes heard once a note has just sounded, so the next is half a second
/// away.
fn between_notes(harness: &mut Harness, script: &Script) -> Result<usize, String> {
    let before = reading::notes(harness, script)?.len();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let now = reading::notes(harness, script)?.len();
        if now > before {
            return Ok(now);
        }
        if Instant::now() >= deadline {
            return Err("No note within 2 s while playing".into());
        }
        reading::frame(harness);
    }
}

/// The first note after the `heard` first is `head`, and the loop stays.
fn first_note(
    harness: &mut Harness,
    script: &Script,
    what: &str,
    heard: usize,
    head: u8,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let notes = reading::notes(harness, script)?;
        if let Some(&first) = notes.get(heard) {
            if first != head {
                return Err(format!("After {what}: {notes:?} from {heard}, not {head}"));
            }
            break;
        }
        if Instant::now() >= deadline {
            return Err(format!("After {what}: no note after {notes:?}"));
        }
        reading::frame(harness);
    }
    let transport = Transport::read(harness, script)?;
    match transport.loops(LOOP) && transport.playing {
        true => Ok(()),
        false => Err(format!("After {what}: {transport:?}")),
    }
}

/// How far the playhead's line is from the timeline's playhead, in beats, at most.
fn playhead_line(harness: &mut Harness, script: &Script) -> Result<f64, String> {
    let mut worst: f64 = 0.0;
    for _ in 0..10 {
        reading::frame(harness);
        let shown = Shown::read(harness)?;
        let line = shown.playhead.ok_or("No playhead line over the rows")?;
        let transport = Transport::read(harness, script)?;
        let apart = (shown.beat(line) - transport.playhead * 2.0).abs();
        worst = worst.max(apart);
    }
    // A frame's playhead is read ahead of the transport's, by the frame's drawing at most.
    match worst < 0.3 {
        true => Ok(worst),
        false => Err(format!(
            "The playhead's line is {worst} beats off the timeline"
        )),
    }
}

/// Zoomed in, a click in a row follows the playhead in the middle of the view; the wheel
/// stops it there. Gives the distance from the middle while following and after the wheel.
fn follows(harness: &mut Harness, script: &Script) -> Result<(f32, f32), String> {
    for _ in 0..3 {
        let top = Shown::read(harness)?.top_bar;
        harness.click(top.center(), PointerButton::Primary);
    }
    let shown = Shown::read(harness)?;
    let middle = shown.view.center().x;
    harness.click(pos2(middle, shown.rows[0]), PointerButton::Primary);
    let mut off: f32 = 0.0;
    for _ in 0..10 {
        reading::frame(harness);
        let line = Shown::read(harness)?.playhead.ok_or("No playhead line")?;
        off = off.max((line - middle).abs());
    }
    if off > 3.0 {
        return Err(format!(
            "While following, the line is {off} px off the middle"
        ));
    }
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(-200.0, 0.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    };
    let at = pos2(middle, shown.rows[1]);
    harness.frame(DEFAULT, vec![Event::PointerMoved(at)]);
    harness.frame(DEFAULT, vec![wheel]);
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        reading::frame(harness);
    }
    let _ = Transport::read(harness, script)?;
    let line = Shown::read(harness)?.playhead;
    let moved = line.map_or(f32::INFINITY, |line| (line - middle).abs());
    match moved > 20.0 {
        true => Ok((off, moved)),
        false => Err(format!(
            "After the wheel the line is still {moved} px off the middle"
        )),
    }
}
