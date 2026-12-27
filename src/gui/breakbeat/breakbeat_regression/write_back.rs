//! A step placed with the mouse in the Step Sequencer goes into the cell's `mml:` in the
//! editor and into a new result, the pane keeping the focus; one `Ctrl+Z` in the editor
//! brings the cell back, and the next step is written into it all the same.
use super::{SILENT_DB, browse, cell, pattern, press, record};
use crate::e2e_script::Script;
use crate::extension::STEP_SEQUENCER;
use crate::gui::clip_panes::step_sequencer_focus;
use crate::gui::dock::{
    Pane,
    e2e_engine::{control, listen},
    harness::{DEFAULT, Harness},
};
use eframe::egui::{
    Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Rect, Shape,
    TouchPhase, vec2,
};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// The literal after each `mml: ` in the editor, with its quotes.
pub(super) fn literals(harness: &Harness) -> Result<Vec<String>, String> {
    let found = harness.editor.code.split("mml: ").skip(1);
    found
        .map(|rest| {
            let quote = rest.chars().next().unwrap_or_default();
            let end = rest[1..].find(quote).ok_or("The mml: has no end")?;
            Ok(rest[..end + 2].to_owned())
        })
        .collect()
}

/// The literal after the only `mml: ` in the editor.
pub(super) fn literal(harness: &Harness) -> Result<String, String> {
    let [literal] = <[String; 1]>::try_from(literals(harness)?)
        .map_err(|found| format!("Not one mml: in the editor: {found:?}"))?;
    Ok(literal)
}

/// Every drawn text in the rect it is clipped to, with that rect.
pub(super) fn texts(harness: &Harness) -> Vec<(String, Rect, Rect)> {
    fn flatten(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect, Rect)>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| flatten(s, clip, out)),
            Shape::Text(text) => {
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                out.push((text.galley.text().to_owned(), rect, clip));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for shape in harness.shapes() {
        flatten(&shape.shape, shape.clip_rect, &mut out);
    }
    out
}

/// Among every pane at once the Step Sequencer is too short to show a row of its grid.
pub(super) fn heighten_grid(harness: &mut Harness) -> Result<(), String> {
    harness.heighten(&Pane::ExtensionInstance {
        name: STEP_SEQUENCER.into(),
        id: pattern::INSTANCE.into(),
    })
}

/// An empty cell of the grid in view, as its step, its pitch and the point in its middle:
/// where the column under a step's number meets the row of a pitch's label.
pub(super) fn empty_cell(
    harness: &mut Harness,
    script: &Script,
) -> Result<(u64, u64, Pos2), String> {
    empty_cell_where(harness, script, |_, _| true)
}

/// The first empty cell in view whose step and pitch are `wanted`; with none in view, the grid
/// is scrolled with the wheel to the row of the first one, as a kit may have more rows than fit.
pub(super) fn empty_cell_where(
    harness: &mut Harness,
    script: &Script,
    wanted: impl Fn(u64, u64) -> bool,
) -> Result<(u64, u64, Pos2), String> {
    let empty = cell(harness, script, "empty cells")?;
    let mut cells = Vec::new();
    for candidate in empty.as_array().ok_or(format!("No grid: {empty}"))? {
        let (Some(step), Some(pitch), Some(label)) = (
            candidate["step"].as_f64(),
            candidate["pitch"].as_f64(),
            candidate["label"].as_str(),
        ) else {
            return Err(format!("Not a cell: {candidate}"));
        };
        cells.push((step as u64, pitch as u64, label));
    }
    let first = (cells.iter().find(|(step, pitch, _)| wanted(*step, *pitch)))
        .ok_or("No empty cell is wanted")?;
    for _ in 0..80 {
        let texts = texts(harness);
        let found = (cells
            .iter()
            .filter(|(step, pitch, _)| wanted(*step, *pitch)))
        .find_map(|&(step, pitch, label)| Some((step, pitch, in_view(&texts, step, label)?)));
        if let Some(found) = found {
            return Ok(found);
        }
        // The rows go down from the highest pitch.
        let (shown, view) = (cells.iter())
            .find_map(|(_, pitch, label)| {
                let row = texts.iter().find(|(text, ..)| text == label)?;
                Some((*pitch, row.2))
            })
            .ok_or("No row of the grid is shown")?;
        let up = first.1 > shown;
        harness.frame(DEFAULT, vec![Event::PointerMoved(view.center())]);
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, if up { 36.0 } else { -36.0 }),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: MouseWheelSource::Wheel,
        };
        harness.frame(DEFAULT, vec![wheel]);
        harness.settle(DEFAULT);
    }
    let drawn: Vec<_> = (texts(harness).iter())
        .filter(|(text, ..)| text.len() <= 3)
        .map(|(text, at, clip)| format!("{text} {at:?} in {clip:?}"))
        .collect();
    Err(format!("No empty cell is in view: {drawn:?}"))
}

/// The middle of the cell of `step` in the row labelled `label`, when it is in view.
fn in_view(texts: &[(String, Rect, Rect)], step: u64, label: &str) -> Option<Pos2> {
    let number = (step + 1).to_string();
    (texts.iter().filter(|(text, ..)| text == label)).find_map(|(_, row, clip)| {
        let (_, column, _) = texts
            .iter()
            .find(|(text, at, c)| *text == number && c == clip && at.top() < row.top())?;
        let at = Pos2::new(column.center().x, row.center().y);
        // Clear of the scroll bars over the edges, which take a click there.
        clip.shrink(14.0).contains(at).then_some(at)
    })
}

/// Clicks an empty cell, and frames until the editor's literal and `drum.wav` have changed
/// and the new result loops; how long each took.
fn place_step(harness: &mut Harness, script: &Script) -> Result<Value, String> {
    let before = literal(harness)?;
    let drum = browse::buffer("drum.wav")?;
    let (step, pitch, at) = empty_cell(harness, script)?;
    let clicked = Instant::now();
    harness.click(at, PointerButton::Primary);
    let (mut written, mut drum_made) = (None, None);
    loop {
        listen(harness, 20)?;
        let ms = clicked.elapsed().as_millis();
        if written.is_none() && literal(harness)? != before {
            written = Some(ms);
        }
        if drum_made.is_none() && browse::buffer("drum.wav")? != drum {
            drum_made = Some(ms);
        }
        if written.is_some() && drum_made.is_some() && !crate::buffers::making() {
            let placed = cell(harness, script, "placed")?;
            if placed["clips"].as_f64() == Some(1.0) && placed["playing"] == true {
                break;
            }
        }
        if clicked.elapsed() > Duration::from_secs(60) {
            return Err(format!(
                "Step {step} of {pitch}: written {written:?}, drum.wav made {drum_made:?}, \
                 mml {}, error {:?}",
                literal(harness)?,
                harness.editor.error
            ));
        }
    }
    let focus = step_sequencer_focus(&(STEP_SEQUENCER.to_owned(), Some(pattern::INSTANCE.into())));
    let focused = harness.ctx.memory(|memory| memory.has_focus(focus));
    // The grid shows the notes of the drum.mid made anew.
    let heads = pattern::wait_shown(harness, script)?["heads"].clone();
    let placed = (step as f64, pitch as f64);
    let details = json!({"placed": placed, "from": before, "to": literal(harness)?,
        "written_ms": written, "drum_made_ms": drum_made,
        "looped_ms": clicked.elapsed().as_millis(), "focused": focused});
    let shown = serde_json::from_value::<Vec<(f64, f64)>>(heads.clone())
        .is_ok_and(|heads| heads.contains(&placed));
    if !focused || !shown || !harness.editor.error.is_empty() {
        return Err(format!(
            "{details}: heads {heads}, error {:?}",
            harness.editor.error
        ));
    }
    Ok(details)
}

/// The middle of the part of the editor in view.
pub(super) fn editor_point(harness: &Harness) -> Result<Pos2, String> {
    texts(harness)
        .into_iter()
        .find(|(text, ..)| text.contains("mml: "))
        .map(|(_, _, clip)| clip.center())
        .ok_or("The editor is not drawn".into())
}

pub(super) fn check(harness: &mut Harness, script: &Script, path: &Path) -> Result<(), String> {
    heighten_grid(harness)?;
    let code = harness.editor.code.clone();
    let first = place_step(harness, script)?;

    let at = browse::scroll_to(harness, "result.wav")?;
    let heard = record(harness, script, path, 1500, |harness| {
        harness.click(at, PointerButton::Primary);
        Ok(())
    })?;

    let at = editor_point(harness)?;
    harness.click(at, PointerButton::Primary);
    press(harness, "Ctrl+Z");
    let undone = harness.editor.code == code;
    let after_undo = literal(harness)?;

    let second = place_step(harness, script)?;
    let case = json!({"first": first, "result_db": heard.rms_db(), "undone": undone,
        "after_undo": after_undo, "second": second});
    control(harness)?
        .log
        .event("amen_break_write_back", case.clone())?;
    if heard.rms_db() <= SILENT_DB || !undone {
        return Err(format!("The pattern written back: {case}"));
    }
    Ok(())
}
