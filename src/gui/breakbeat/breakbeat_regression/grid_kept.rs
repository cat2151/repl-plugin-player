//! The Step Sequencer keeps its grid while a step placed in it makes everything again: every
//! state of `repl.stepSequencer` and every frame, read after each engine poll, has rows and
//! no error, though the render's track plays at tempos of its own. A step placed while the
//! slices render is kept, and after the making the timeline the panes draw has the tempo map
//! of UAPMD and the grid is drawn, also once the button is clicked again.
use super::{browse, cell, pattern, while_making, write_back};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::{DEFAULT, Harness},
};
use ::step_sequencer::pane_model::view;
use eframe::egui::Shape;
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// What went wrong in the pane, as the script and as the frame show it.
pub(super) fn faults(harness: &mut Harness, script: &Script) -> Result<Vec<String>, String> {
    let mut faults = Vec::new();
    let state = cell(harness, script, "grid")?;
    if state["error"] != "none" || state["rows"].as_f64().unwrap_or(0.0) < 1.0 {
        faults.push(format!("state {state}"));
    }
    harness.editor.refresh_timeline();
    harness.frame(DEFAULT, vec![]);
    let Some(timeline) = &harness.editor.timeline else {
        return Err(harness.editor.timeline_error.clone());
    };
    let track = view::track_id(pattern::INSTANCE).ok_or("The pane has no track")?;
    let shown = view::shown(pattern::INSTANCE, timeline, &track, None, None);
    if shown.error.is_some() || shown.grid.is_none() {
        faults.push(format!("drawn {:?}", shown.error));
    }
    let labels: Vec<String> = (shown.grid.iter().flat_map(|grid| &grid.rows))
        .map(|row| row.label.clone())
        .collect();
    let in_view = (write_back::texts(harness).iter())
        .any(|(text, at, clip)| clip.contains(at.center()) && labels.contains(text));
    if !in_view {
        faults.push("no row is in view".into());
    }
    let drawn_error = super::leaves(harness).iter().any(
        |shape| matches!(shape, Shape::Text(text) if text.galley.text().contains("outside the clip")),
    );
    if drawn_error {
        faults.push("the pane draws the error".into());
    }
    Ok(faults)
}

/// The timeline the panes draw has UAPMD's tempo map, and the pane its grid.
pub(super) fn settled(harness: &mut Harness, script: &Script, when: &str) -> Result<(), String> {
    let faults = faults(harness, script)?;
    let timeline = harness.editor.timeline.as_ref().ok_or("No timeline")?;
    let drawn = timeline.heavy.tempo_map["tempos"].clone();
    let tempos = cell(harness, script, "grid")?["tempos"].clone();
    let points = |tempos: &Value| -> Vec<(f64, f64)> {
        (tempos.as_array().into_iter().flatten())
            .filter_map(|t| Some((t["seconds"].as_f64()?, t["bpm"].as_f64()?)))
            .collect()
    };
    if !faults.is_empty() || points(&drawn) != points(&tempos) {
        return Err(format!(
            "{when}: {faults:?}, tempos {drawn}, UAPMD's {tempos}"
        ));
    }
    Ok(())
}

/// Run once while the slices render.
type AtSlices<'a> = &'a mut dyn FnMut(&mut Harness) -> Result<(), String>;

/// Engine polls until everything is made, the pane looked at after each, and `at_slices` run
/// once while the slices render; how many looks there were and what was wrong in them.
fn watch(
    harness: &mut Harness,
    script: &Script,
    mut at_slices: Option<AtSlices>,
) -> Result<(usize, Vec<String>), String> {
    // Put anew for every making, if with the same bytes.
    let before = browse::buffer("chop.mid")?.ok_or("No chop.mid")?;
    let put = || -> Result<bool, String> {
        let now = browse::buffer("chop.mid")?.ok_or("No chop.mid")?;
        Ok(!Arc::ptr_eq(&now, &before))
    };
    let (mut looks, mut wrong) = (0, Vec::new());
    let started = Instant::now();
    // The edited measure plays before the making.
    let mut made = false;
    while crate::buffers::making() || !made {
        made |= crate::buffers::making();
        if started.elapsed() > Duration::from_secs(60) {
            return Err("The making does not end".into());
        }
        control(harness)?.poll()?;
        // The slices' SMF is put a poll before its render begins.
        if at_slices.is_some() && put()? {
            control(harness)?.poll()?;
            wrong.extend(faults(harness, script)?);
            if cell(harness, script, "history step open")? != json!(true) {
                return Err("The slices do not render".into());
            }
            (at_slices.take().expect("checked"))(harness)?;
        }
        looks += 1;
        wrong.extend(faults(harness, script)?);
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok((looks, wrong))
}

pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let errors_before = while_making::errors(harness)?.len();
    harness.editor.error.clear();
    let start = while_making::heads(harness, script)?;
    let result = |of: &str| -> Result<usize, String> {
        Ok(browse::buffer("result.wav")?
            .ok_or(format!("No result.wav {of}"))?
            .len())
    };
    let bytes = result("before")?;

    let (first, _) = while_making::place(harness, script)?;
    let (looks, mut wrong) = watch(harness, script, None)?;
    settled(harness, script, "After a making")?;
    while_making::wait_made(harness, script)?;

    let (second, _) = while_making::place(harness, script)?;
    let mut third = None;
    let mut place = |harness: &mut Harness| {
        third = Some(while_making::place(harness, script)?.0);
        Ok(())
    };
    let (more, more_wrong) = watch(harness, script, Some(&mut place))?;
    wrong.extend(more_wrong);
    let third = third.ok_or("No step was placed while the slices rendered")?;
    while_making::wait_made(harness, script)?;
    settled(
        harness,
        script,
        "After a step placed while the slices rendered",
    )?;
    let made = while_making::heads(harness, script)?;
    let mml = write_back::literal(harness)?;
    let made_bytes = result("after")?;

    pattern::click(harness)?;
    listen(harness, 300)?;
    settled(harness, script, "After the button")?;

    let errors = while_making::errors(harness)?.split_off(errors_before);
    wrong.dedup();
    let case = json!({"placed": [first, second, third], "looks": looks + more, "wrong": wrong,
        "mml": mml, "result_bytes": [bytes, made_bytes], "errors": errors,
        "pane_error": harness.editor.error});
    control(harness)?
        .log
        .event("amen_break_grid_kept", case.clone())?;
    if !wrong.is_empty()
        || ![first, second, third]
            .iter()
            .all(|head| made.contains(head))
        || made.len() != start.len() + 3
        || made_bytes != bytes
        || !errors.is_empty()
        || !harness.editor.error.is_empty()
    {
        return Err(format!("The grid while making: {case}; notes {made:?}"));
    }
    Ok(())
}
