//! `--e2e arpeggiator-realtime-pane`: the user's way through the realtime arpeggiator. The
//! built-in `try-arpeggiator-realtime` runs as a picked snippet and opens its pane, titled
//! apart from the timeline one and without the loop choice. Every choice picked in the
//! docked tab changes the notes reaching the instrument without a gap in the master output,
//! and the note the timeline shows at its playhead is the one that sounds, before and after
//! the tempo changes. With a song it plays on the song's beat. The tab's × stops it, and
//! choosing it and `try-arpeggiator` in turn leaves one arpeggio sounding at a time and
//! nothing behind. The test-owned cells are `tests/e2e/arpeggiator-realtime-pane.js`.
use super::arpeggiator_regression::{key, pick, scroll, select_snippet, type_progression};
use crate::gui::dock::{
    Pane,
    e2e_engine::{call, control, listen},
    harness::{DEFAULT, Harness},
};
use crate::{control::Control, e2e_script::Script, script_ui::Widget};
use eframe::egui::{self, Key, Modifiers, PointerButton};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const SNIPPET: &str = "try-arpeggiator-realtime";
const TIMELINE: &str = "try-arpeggiator";
const ID: &str = "arpeggiator";
const CASE: &str = "arpeggiator-realtime-pane";
/// The progression the gaps are measured on.
const PROGRESSION: &str = "IV-I";
const NEXT_PROGRESSION: &str = "I-IV";
/// How far the timeline may show a note from where it sounds: about the time between the read
/// of the timeline and that of the sounding note, which was up to 18 ms.
const LAG_MS: f64 = 30.0;

pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    crate::script_ui::enable(true);
    let mut harness = Harness::new();
    harness.editor.control = Some(app);
    let result = check(&mut harness, script);
    crate::script_ui::enable(false);
    let app = harness
        .editor
        .control
        .take()
        .expect("the engine stays in the editor");
    (app, result)
}

fn record(harness: &mut Harness, title: &str, value: &Value) -> Result<(), String> {
    control(harness)?.log.event(
        "e2e_cell",
        json!({"case": CASE, "title": title, "value": value}),
    )
}

/// The cell `title`'s result once it stops waiting.
fn checked(
    harness: &mut Harness,
    script: &Script,
    title: &str,
    args: Value,
) -> Result<Value, String> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        listen(harness, 250)?;
        let value = call(harness, script, title, &args)?;
        if value.get("pending").is_none() {
            record(harness, title, &value)?;
            return Ok(value);
        }
        if Instant::now() > deadline {
            return Err(format!("{title}: {} after {args}", value["pending"]));
        }
    }
}

fn widgets() -> Result<Vec<Widget>, String> {
    crate::script_ui::snapshot()
        .into_iter()
        .find(|window| window.id == ID)
        .map(|window| window.widgets)
        .ok_or("the arpeggiator pane is gone".into())
}

fn index_of(widgets: &[Widget], id: &str) -> Result<usize, String> {
    widgets
        .iter()
        .position(|widget| widget.id == id)
        .ok_or(format!("the pane has no {id} choice"))
}

/// Runs a snippet and docks the pane it opens in its own window.
fn open(harness: &mut Harness, snippet: &str) -> Result<(), String> {
    select_snippet(harness, snippet)?;
    let pane = Pane::Script(ID.into());
    if harness.editor.layout.floating_panes().contains(&pane) {
        harness.dock()?;
    }
    if !harness.in_tree(&pane) {
        return Err(format!("{snippet} opened no arpeggiator pane"));
    }
    harness.heighten(&pane)
}

/// Picks option `label` of choice `id` unless it is picked, and waits for its notes.
fn set_choice(harness: &mut Harness, script: &Script, id: &str, label: &str) -> Result<(), String> {
    let widgets = widgets()?;
    let index = index_of(&widgets, id)?;
    let target = (widgets[index]
        .options
        .iter()
        .position(|option| option == label))
    .ok_or(format!("{id} has no option {label}"))?;
    if widgets[index].value != target {
        let mark = call(harness, script, "mark", &json!({}))?;
        pick(harness, index, target)?;
        let args = json!({"widget": null, "index": null, "mark": mark, "measure": false});
        checked(harness, script, "check", args)?;
    }
    Ok(())
}

/// Types `after` over the progression `before` and submits it.
fn submit_progression(harness: &mut Harness, before: &str, after: &str) -> Result<(), String> {
    scroll(harness, 180.0)?;
    type_progression(harness, before, after)?;
    harness.frame(DEFAULT, vec![key(Key::Enter, Modifiers::NONE)]);
    Ok(())
}

/// Picks `target` in choice `index` and checks the notes that follow.
fn change(
    harness: &mut Harness,
    script: &Script,
    index: usize,
    target: usize,
) -> Result<Value, String> {
    let widget = widgets()?[index].clone();
    let mark = call(harness, script, "mark", &json!({}))?;
    let picked = pick(harness, index, target)?;
    let args = json!({"widget": widget.id, "index": picked, "mark": mark, "measure": true});
    checked(harness, script, "check", args)
}

/// Reads the timeline 30 times and finds, each time, how far its playhead is from the nearest
/// note shown with the pitch that sounds, in ms: positive when the note is shown later than
/// it sounds. Without a song the notes also fill four beats on each side of the playhead.
fn shown(harness: &mut Harness, script: &Script, song: bool) -> Result<Value, String> {
    let mut lags = vec![];
    while lags.len() < 30 {
        listen(harness, 70)?;
        harness.editor.refresh_timeline();
        let view = (harness.editor.timeline.as_ref())
            .ok_or("no timeline snapshot")?
            .project();
        let sounding = call(harness, script, "sounding", &json!({}))?;
        let beat = view.playhead_after(harness.editor.timeline_at.elapsed().as_secs_f64());
        let track = view.arpeggio.ok_or("the timeline shows no arpeggio")?;
        let mut notes: Vec<_> = (view.tracks[track].clips.last().into_iter())
            .flat_map(|clip| &clip.notes)
            .map(|note| (note.pitch, note.start, note.end))
            .collect();
        notes.sort_by(|a, b| a.1.total_cmp(&b.1));
        if !song {
            let from = (beat - 4.0).max(0.0);
            let joined = notes
                .windows(2)
                .all(|pair| (pair[0].2 - pair[1].1).abs() < 1e-6);
            let covered = notes.first().is_some_and(|first| first.1 <= from)
                && notes.last().is_some_and(|last| last.2 >= beat + 4.0);
            if !joined || !covered {
                return Err(format!("At beat {beat} the notes leave a hole: {notes:?}"));
            }
        }
        let pitch = sounding
            .as_u64()
            .ok_or(format!("Nothing sounds at beat {beat}"))?;
        let lag = (notes.iter())
            .filter(|note| u64::from(note.0) == pitch)
            .map(|&(_, start, end)| (start - beat).max(0.0) - (beat - end).max(0.0))
            .min_by(|a, b| a.abs().total_cmp(&b.abs()))
            .ok_or(format!(
                "At beat {beat} the timeline shows no {pitch}: {notes:?}"
            ))?;
        lags.push((lag * 60.0 / view.tempo * 1000.0).round());
    }
    let worst = lags
        .iter()
        .copied()
        .fold(0.0, |worst: f64, lag| worst.max(lag.abs()));
    if worst > LAG_MS {
        return Err(format!("The timeline is off the sound by {lags:?} ms"));
    }
    Ok(json!({"lags": lags, "worst": worst}))
}
fn close_tab(harness: &mut Harness, script: &Script) -> Result<Value, String> {
    let tab = harness
        .text(crate::i18n::t("arp_title_realtime"))
        .ok_or("no tab of the realtime arpeggiator pane")?;
    // The tab's × sits right of its title.
    harness.click(
        egui::pos2(tab.right() + 10.0, tab.center().y),
        PointerButton::Primary,
    );
    listen(harness, 300)?;
    if harness.in_tree(&Pane::Script(ID.into())) || !crate::script_ui::snapshot().is_empty() {
        return Err("the tab's × did not close the arpeggiator pane".into());
    }
    let closed = call(harness, script, "closed", &json!({}))?;
    record(harness, "closed", &closed)?;
    Ok(closed)
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    harness.settle(DEFAULT);
    control(harness)?.run(&script.lib)?;
    call(harness, script, "start", &json!({}))?;
    open(harness, SNIPPET)?;
    if harness.text(crate::i18n::t("arp_title_realtime")).is_none() {
        return Err("the pane is not titled as the realtime one".into());
    }
    if index_of(&widgets()?, "loop").is_ok() {
        return Err("the realtime pane has a loop choice".into());
    }
    let opened = call(harness, script, "opened", &json!({}))?;
    record(harness, "opened", &opened)?;
    let first = json!({"widget": null, "index": null, "mark": 0, "measure": false});
    checked(harness, script, "check", first)?;
    let at_start = shown(harness, script, false)?;

    // The range and the progression the gaps are measured on.
    set_choice(harness, script, "octaves", "1")?;
    set_choice(harness, script, "offset", "+1")?;
    set_choice(harness, script, "velocity", "100")?;
    let progression = opened["progression"].as_str().unwrap_or_default();
    if progression != PROGRESSION {
        let mark = call(harness, script, "mark", &json!({}))?;
        submit_progression(harness, progression, PROGRESSION)?;
        let args = json!({"widget": null, "index": null, "mark": mark, "measure": false});
        checked(harness, script, "check", args)?;
    }

    let mut picks = vec![];
    let list = widgets()?;
    for (index, widget) in list.iter().enumerate().filter(|(_, w)| w.kind == "choice") {
        // Every type and base; one other option of the rest.
        let times = match widget.id.as_str() {
            "type" | "base" => widget.options.len() - 1,
            _ => 1,
        };
        for _ in 0..times {
            let current = widgets()?[index].value;
            picks.push(change(
                harness,
                script,
                index,
                (current + 1) % widget.options.len(),
            )?);
        }
    }
    // The progression, typed while the notes are made of it.
    let base = index_of(&list, "base")?;
    let chords = (list[base].options.iter())
        .position(|option| option == crate::i18n::t("arp_progression"))
        .ok_or("no progression option")?;
    if widgets()?[base].value != chords {
        picks.push(change(harness, script, base, chords)?);
    }
    let mark = call(harness, script, "mark", &json!({}))?;
    submit_progression(harness, PROGRESSION, NEXT_PROGRESSION)?;
    let args =
        json!({"widget": "progression", "index": NEXT_PROGRESSION, "mark": mark, "measure": true});
    picks.push(checked(harness, script, "check", args)?);
    let after_changes = shown(harness, script, false)?;
    let closed = close_tab(harness, script)?;

    // With a song.
    call(harness, script, "add song", &json!({}))?;
    let mark = call(harness, script, "mark", &json!({}))?;
    open(harness, SNIPPET)?;
    let song = checked(harness, script, "song check", json!({"mark": mark}))?;
    let with_song = shown(harness, script, true)?;

    // The two players in turn.
    let mut switched = vec![];
    for (snippet, player) in [
        (TIMELINE, "timeline"),
        (SNIPPET, "realtime"),
        (TIMELINE, "timeline"),
    ] {
        let mark = call(harness, script, "mark", &json!({}))?;
        select_snippet(harness, snippet)?;
        let args = json!({"player": player, "mark": mark});
        switched.push(checked(harness, script, "switched", args)?);
    }
    let pane = Pane::Script(ID.into());
    if harness.editor.layout.floating_panes().contains(&pane) {
        harness.dock()?;
    }
    let tab = harness
        .text(crate::i18n::t("arp_title"))
        .ok_or("no tab of the timeline arpeggiator pane")?;
    harness.click(
        egui::pos2(tab.right() + 10.0, tab.center().y),
        PointerButton::Primary,
    );
    listen(harness, 300)?;
    let last = call(harness, script, "closed", &json!({}))?;
    control(harness)?.log.event(
        "arpeggiator_realtime_pane_verified",
        json!({"picks": picks, "shown": [at_start, after_changes, with_song], "closed": [closed, last],
            "song": song, "switched": switched}),
    )
}
