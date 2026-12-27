//! `--e2e song`: the user's way from the Pattern list to the Song pane. Two patterns on track 0
//! start with C4, the second turned into E4 by the step sequencer; they are dragged to measure
//! 1 of lanes 1 and 2, framed with their names (`look`), the drop on the last lane adding an
//! empty one below, a failed drop or
//! drag showing why beside the trash (`errors`), and `▶` plays both
//! with the playhead's lines drawn, `■` in its place stopping them (`transport`); G4 added to the first pattern's audition is heard when `▶`
//! plays the Song again, a right click comments a placement out and back in (`comment_out`),
//! and a clip the Song did not write stays. The keys move a cursor and place, move, comment out
//! and take out a placement (`keys`); `E` auditions a placement's pattern, and `Escape`, the
//! Pattern list's `j` and `f` choose another pattern and place it (`candidates`). A left click on a placement plays from its measure (`play_from`) and shows its
//! pattern in an Event List (`show`), whose playing mark follows it (`follow`); a drag on the
//! measure numbers repeats measures (`repeat`); an Event List
//! edit of a Song clip goes into its pattern and the pattern's other placements (`write_back`).
//! A placement dragged moves without playing, the trash takes it out, and the auditioned
//! pattern dropped on the trash is deleted with its clip. Last, the built-in `try-pattern-song`
//! runs twice without an error, opens its panes, and the Song draws the playhead where its
//! auditioned pattern is placed; then `+` on track 1 is heard from track 1's instrument and
//! shown in the snippet's Pattern Sequencer, and a C4 held by the pattern on track 0 stops at
//! another `+` on track 1.
//! The test-owned cells are `tests/e2e/song.js`.
use super::pattern_list_regression::{plus, wait_pattern};
use crate::gui::dock::{
    Pane,
    e2e_engine::{control, listen},
    harness::{DEFAULT, Harness},
};
use crate::{control::Control, e2e_script::Script, snippets::Library};
use eframe::egui::{
    Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Rect, TouchPhase, vec2,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

mod candidates;
mod comment_out;
mod errors;
mod follow;
mod keys;
mod lanes;
mod look;
mod play_from;
mod repeat;
mod show;
mod transport;
mod write_back;

use lanes::{lane_name, lane_names, song_cell};

const CASE: &str = "song";
const C4: u8 = 60;
const E4: u8 = 64;
const G4: u8 = 67;
const SNIPPET: &str = "try-pattern-song";

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let enabled = [
        crate::extension::PATTERN_LIST,
        crate::extension::SONG,
        crate::extension::EVENT_LIST,
    ]
    .map(str::to_owned);
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.control = Some(app);
    crate::script_ui::enable(true);
    let result = check(&mut harness, script).and_then(|()| pick_snippet(&mut harness, script));
    crate::script_ui::enable(false);
    (harness.editor.control.take().unwrap(), result)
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

/// The drawn `needle` on the row of `row` and right of it.
pub(super) fn beside(harness: &Harness, row: &str, needle: &str) -> Result<Rect, String> {
    let same_row = |a: &Rect, b: &Rect| (a.center().y - b.center().y).abs() < a.height() / 2.0;
    let rows = harness.text_rects(row);
    (harness.text_rects(needle).into_iter())
        .find(|r| (rows.iter()).any(|l| same_row(l, r) && l.right() <= r.left()))
        .ok_or(format!("No {needle:?} on the row of {row:?}"))
}

fn drop_on(harness: &mut Harness, pattern: u64, to: Pos2) -> Result<usize, String> {
    let from = harness
        .text(&format!("Pattern {pattern}"))
        .ok_or(format!("Pattern {pattern} is not drawn"))?;
    harness.drag(from.center(), to);
    let state = &harness.editor.pattern_song.state;
    Ok(state.collection.placements.len())
}

/// A wheel turn of `delta` points at `at`; a negative `delta` scrolls down. `at` is best
/// taken before any scroll, as what marks it may be scrolled out of the pane.
/// egui spreads a wheel turn over frames and scrolls whatever is under the pointer then, so
/// the frames go on with the pointer at `at` until the turn is spent.
pub(super) fn wheel(harness: &mut Harness, at: Pos2, delta: f32) {
    harness.frame(DEFAULT, vec![Event::PointerMoved(at)]);
    let wheel = Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, delta),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: MouseWheelSource::Wheel,
    };
    harness.frame(DEFAULT, vec![wheel]);
    for _ in 0..240 {
        if !harness.ctx.input(|input| input.is_scrolling()) {
            break;
        }
        harness.frame(DEFAULT, vec![]);
    }
    harness.settle(DEFAULT);
}

/// Drags the placement at `at` to the trash, which takes it out of the Song.
fn trash_placement(harness: &mut Harness, at: Pos2) -> Result<(), String> {
    let trash = harness.text("🗑").ok_or("No trash in the Song pane")?;
    harness.drag(at, trash.center());
    Ok(())
}

/// `▶` of the Song pane, after the timeline was stopped: a read draws `▶` in place of `■`.
pub(super) fn press_play(harness: &mut Harness) -> Result<usize, String> {
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    let play = transport::shown(harness, "▶")?;
    harness.click(play.center(), PointerButton::Primary);
    let state = &harness.editor.pattern_song.state;
    let song = state.song.as_ref().ok_or("▶ wrote no Song")?;
    Ok(song.clips.len())
}

/// Note Ons by pitch until every one of `pitches` reached the instrument.
fn hear(harness: &mut Harness, script: &Script, pitches: &[u8]) -> Result<Value, String> {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        listen(harness, 100)?;
        let ons = cell(harness, script, "note-ons")?;
        if pitches
            .iter()
            .all(|p| ons[p.to_string()].as_f64() >= Some(1.0))
        {
            return Ok(ons);
        }
        if Instant::now() >= deadline {
            return Err(format!("Of {pitches:?} the instrument heard {ons}"));
        }
    }
}

/// The playhead's lines drawn in the next settled frame.
fn drawn_lines(harness: &mut Harness) -> Vec<[Pos2; 2]> {
    use eframe::egui::{Color32, Stroke, epaint::Shape};
    let playing = Stroke::new(2.0, Color32::from_rgb(0xfd, 0x97, 0x1f));
    fn find(shape: &Shape, playing: Stroke, found: &mut Vec<[Pos2; 2]>) {
        match shape {
            Shape::LineSegment { points, stroke } if *stroke == playing => found.push(*points),
            Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, playing, found)),
            _ => {}
        }
    }
    harness.settle(DEFAULT);
    let mut found = vec![];
    for shape in harness.shapes() {
        find(&shape.shape, playing, &mut found);
    }
    found
}

/// The playhead's lines while the Song plays: one in each lane's playing measure and one in
/// each of the two sounding patterns.
fn playing_lines(harness: &mut Harness) -> Result<(), String> {
    let expected = harness.editor.pattern_song.state.collection.lanes.len() + 2;
    let lines = drawn_lines(harness).len();
    (lines == expected).then_some(()).ok_or(format!(
        "The playing Song drew {lines} playhead lines, not {expected}"
    ))
}

/// The snippet auditions its pattern, placed at measure 1 of lane 1: the Song follows it there.
fn follows_audition(harness: &mut Harness) -> Result<(), String> {
    let lines = drawn_lines(harness);
    let lanes = lane_names(harness, 1);
    let on_lane = |[top, bottom]: &[Pos2; 2], lane: &Rect| {
        top.x > lane.right() && top.y <= lane.center().y && bottom.y >= lane.center().y
    };
    (lines.iter())
        .any(|line| lanes.iter().any(|lane| on_lane(line, lane)))
        .then_some(())
        .ok_or(format!(
            "No playhead line on Lane 1 while {SNIPPET} auditions: {lines:?}"
        ))
}

fn user_clip_stays(harness: &mut Harness, script: &Script, clip: &Value) -> Result<(), String> {
    let ids = cell(harness, script, "track 0 clip ids")?;
    let stays = ids.as_array().is_some_and(|ids| ids.contains(clip));
    stays
        .then_some(())
        .ok_or(format!("The user's clip {clip} is gone from {ids}"))
}

/// The placement of `pattern` at measure 1 of lane 1, dragged to measure 3, then to the trash;
/// last the auditioned `pattern` itself to the trash, which takes its clip off the timeline.
fn move_and_trash(
    harness: &mut Harness,
    script: &Script,
    pattern: u64,
    user_clip: &Value,
) -> Result<(), String> {
    let placements = |harness: &Harness| {
        let c = &harness.editor.pattern_song.state.collection;
        (c.placements.iter()).map(|p| p.measure).collect::<Vec<_>>()
    };
    let (from, to) = (song_cell(harness, 1, 1)?, song_cell(harness, 1, 3)?);
    harness.drag(from, to);
    if placements(harness) != [3] {
        return Err(format!(
            "A drag to measure 3 left {:?}",
            placements(harness)
        ));
    }
    if harness.editor.pattern_song.state.song.is_some() {
        return Err("A drag of a placement played the Song".into());
    }
    let trash = harness
        .text("🗑")
        .ok_or("No trash in the Song pane")?
        .center();
    harness.drag(to, trash);
    if !placements(harness).is_empty() {
        return Err(format!("The trash left {:?}", placements(harness)));
    }
    let audition = (harness.editor.pattern_song.state.audition.as_ref())
        .filter(|a| a.pattern == pattern)
        .map(|a| a.clip_id.clone())
        .ok_or(format!("Pattern {pattern} is not auditioned"))?;
    let card = (harness.text(&format!("Pattern {pattern}")))
        .ok_or(format!("Pattern {pattern} is not drawn"))?;
    harness.drag(card.center(), trash);
    let song = &harness.editor.pattern_song.state;
    if song.collection.pattern(pattern).is_some() || song.audition.is_some() {
        return Err(format!("The trash left Pattern {pattern} or its audition"));
    }
    let ids = cell(harness, script, "track 0 clip ids")?;
    if ids
        .as_array()
        .is_some_and(|ids| ids.contains(&json!(audition)))
    {
        return Err(format!("The audition clip {audition} stays in {ids}"));
    }
    user_clip_stays(harness, script, user_clip)
}

/// Runs the built-in snippet twice, as picking it twice does, and finds its panes.
fn pick_snippet(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let snippet = Library::default()
        .load()?
        .into_iter()
        .find(|snippet| snippet.group == "Built-in" && snippet.name == SNIPPET)
        .ok_or(format!("no built-in {SNIPPET}"))?;
    for _ in 0..2 {
        let request = crate::snippet_insert::insert(&mut String::new(), 0, &snippet);
        control(harness)?.run_request_result(&request)?;
        harness.settle(DEFAULT);
    }
    let panes = [
        (crate::extension::PATTERN_LIST, "patterns"),
        (crate::extension::SONG, "song"),
        (crate::extension::PATTERN_SEQUENCER, "sequencer"),
    ];
    for (name, id) in panes {
        let pane = Pane::ExtensionInstance {
            name: name.into(),
            id: id.into(),
        };
        if !harness.in_tree(&pane) {
            return Err(format!("{SNIPPET} did not open {name} {id:?}"));
        }
    }
    let state = &harness.editor.pattern_song.state;
    let first = state.collection.patterns.first().map(|p| p.id);
    if first.is_none() || harness.editor.pattern_song.sequencers.shown != first {
        return Err(format!(
            "{SNIPPET} shows {:?} in the Pattern Sequencer, not {first:?}",
            harness.editor.pattern_song.sequencers.shown
        ));
    }
    follows_audition(harness)?;
    new_on_track_1(harness, script)?;
    switch_releases(harness, script)
}

/// The snippet's pattern on track 0 holding C4 through its measure, then `+` on track 1: the
/// held C4 of track 0's instrument stops.
fn switch_releases(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let state = &harness.editor.pattern_song.state;
    let first = (state.collection.patterns.first())
        .map(|p| p.id)
        .ok_or("The snippet made no pattern")?;
    harness.click_text(&format!("Pattern {first}"), PointerButton::Primary)?;
    let held = cell(harness, script, "hold C4 on track 0")?;
    let at = plus(harness, "Track 1").ok_or("No + on the row of Track 1")?;
    harness.click(at.center(), PointerButton::Primary);
    listen(harness, 100)?;
    cell(harness, script, "track 0 released")
        .map(|_| ())
        .map_err(|error| format!("After + on track 1 with {held} held: {error}"))
}

/// `+` on track 1 after the snippet: its C4 reaches track 1's instrument.
fn new_on_track_1(harness: &mut Harness, script: &Script) -> Result<(), String> {
    cell(harness, script, "trace the plugin input")?;
    let at = plus(harness, "Track 1").ok_or("No + on the row of Track 1")?;
    harness.click(at.center(), PointerButton::Primary);
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        listen(harness, 100)?;
        let heard = cell(harness, script, "track 1 after +")?;
        let made = harness.editor.pattern_song.state.collection.patterns.last();
        let shown =
            made.is_some_and(|p| harness.editor.pattern_song.sequencers.shown == Some(p.id));
        if shown && heard["ons"].as_f64() >= Some(1.0) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("After + on track 1: {heard}, shown {shown}"));
        }
    }
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    cell(harness, script, "clear track 0")?;
    let user_clip = cell(harness, script, "put a clip of the user")?;
    harness.editor.refresh_timeline();
    harness.settle(DEFAULT);
    for name in [crate::extension::PATTERN_LIST, crate::extension::SONG] {
        if !harness.in_tree(&Pane::Extension(name.into())) {
            return Err(format!("No {name} in the dock"));
        }
    }
    for _ in 0..2 {
        let at = plus(harness, "Track 0").ok_or("No + on the row of Track 0")?;
        harness.click(at.center(), PointerButton::Primary);
    }
    let patterns = &harness.editor.pattern_song.state.collection.patterns;
    let [first, second] = match &patterns[..] {
        [a, b] => [a.id, b.id],
        _ => return Err(format!("+ twice made {} patterns", patterns.len())),
    };
    wait_pattern(harness, first, &[C4], "A pattern made with +")?;
    harness.click_text(&format!("Pattern {second}"), PointerButton::Primary)?;
    let placed = cell(harness, script, "C4 to E4")?;
    wait_pattern(harness, second, &[E4], &format!("E4 ({placed})"))?;

    let lane_1 = song_cell(harness, 1, 1)?;
    if drop_on(harness, first, lane_1)? != 1 {
        return Err("A drop on lane 1 placed nothing".into());
    }
    look::name_at_top_left(harness, first, lane_1)?;
    errors::check(harness, second)?;
    let lanes = |harness: &Harness| harness.editor.pattern_song.state.collection.lanes.len();
    if lanes(harness) != 2 {
        return Err(format!(
            "A drop on the last lane left {} lanes",
            lanes(harness)
        ));
    }
    let add = beside(harness, "▶", "+")?;
    harness.click(add.center(), PointerButton::Primary);
    if lanes(harness) != 3 {
        return Err(format!("+ left {} lanes", lanes(harness)));
    }
    // The dock gives the Song too little height for its second lane: scroll it in and back.
    // The measure numbers scroll out with it, so measure 1's column is taken before.
    wheel(harness, lane_1, -200.0);
    let lane_2 = lane_name(harness, 2)?;
    let placed = drop_on(harness, second, Pos2::new(lane_1.x, lane_2.center().y))?;
    wheel(harness, lane_1, 200.0);
    if placed != 2 {
        return Err("A drop on lane 2 placed nothing".into());
    }
    // The rows named `1` and `2` are the first two lanes.
    let c = &harness.editor.pattern_song.state.collection;
    let on: Vec<u64> = c.placements.iter().map(|p| p.lane).collect();
    if on != [c.lanes[0].id, c.lanes[1].id] {
        return Err(format!(
            "The drops on the rows 1 and 2 went to the lanes {on:?}"
        ));
    }

    cell(harness, script, "trace the plugin input")?;
    let written = press_play(harness)?;
    if written != 2 || harness.editor.pattern_song.state.audition.is_some() {
        return Err(format!("▶ wrote {written} clips"));
    }
    let both = hear(harness, script, &[C4, E4])?;
    playing_lines(harness)?;
    user_clip_stays(harness, script, &user_clip)?;
    transport::check(harness, script)?;

    harness.click_text(&format!("Pattern {first}"), PointerButton::Primary)?;
    if harness.editor.pattern_song.state.song.is_some() {
        return Err("The audition left the Song on the timeline".into());
    }
    transport::audition_keeps_play(harness, script)?;
    let placed = cell(harness, script, "place G4")?;
    wait_pattern(harness, first, &[C4, G4], &format!("G4 ({placed})"))?;
    cell(harness, script, "trace the plugin input")?;
    press_play(harness)?;
    let again = hear(harness, script, &[C4, E4, G4])?;
    user_clip_stays(harness, script, &user_clip)?;

    comment_out::check(harness, script, lane_1)?;
    user_clip_stays(harness, script, &user_clip)?;
    keys::check(harness, script, lane_1, second)?;
    candidates::check(harness, script, first, second)?;

    let user_clip_at_1 = cell(harness, script, "user clip at measure 1")?;
    harness.click_text(&format!("Pattern {first}"), PointerButton::Primary)?;
    let audition = (harness.editor.pattern_song.state.audition.as_ref()).map(|a| a.clip_id.clone());
    let edited = cell(harness, script, "edit beside the user clip")?;
    control(harness)?.log.event(
        "song_user_clip_at_measure_1",
        json!({"user": user_clip_at_1, "audition": audition, "edit": edited}),
    )?;
    play_from::check(harness, script, first, second)?;
    repeat::check(harness, script, first, second)?;
    write_back::check(harness, script, first)?;
    move_and_trash(harness, script, first, &user_clip)?;
    control(harness)?.log.event(
        "song_verified",
        json!({"patterns": [first, second], "first": both, "again": again}),
    )
}
