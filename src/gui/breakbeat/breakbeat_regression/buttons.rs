//! The pane's buttons of the kit and of each effect: the browser opens on what the button is of,
//! the first ones and those picked since; the pick takes the place of that effect alone, `+`
//! adds one, a right click takes one out, and without any `drum.wav` is `drum-dry.wav`.
use super::{browse, dry, pattern, while_making};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::Harness,
};
use crate::patch_browser::Kind;
use eframe::egui::{PointerButton, Pos2, vec2};
use serde_json::json;
use std::time::{Duration, Instant};

fn button(harness: &mut Harness, name: &str) -> Result<Pos2, String> {
    browse::scroll_to_text(harness, name, vec2(2.0, 6.0))
}

/// Frames until `done`.
fn until<T>(
    harness: &mut Harness,
    what: &str,
    mut done: impl FnMut() -> Result<Option<T>, String>,
) -> Result<T, String> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(value) = done()? {
            return Ok(value);
        }
        if Instant::now() >= deadline {
            return Err(format!("{what}: not within 30 s: {}", harness.editor.error));
        }
        listen(harness, 20)?;
    }
}

/// Clicks the button `name`; the preset the browser is to open on, nothing being picked.
fn opens_on(harness: &mut Harness, name: &str, kind: Kind) -> Result<Option<String>, String> {
    browse::forget();
    let at = button(harness, name)?;
    harness.click(at, PointerButton::Primary);
    let preset = until(harness, name, || Ok(browse::opened_on(kind)))?;
    Ok(preset.map(|preset| preset.label))
}

/// Clicks the button `name` and picks what the stand-in offers; the preset the browser opened
/// on and the name picked, once everything is made with it.
fn pick(
    harness: &mut Harness,
    script: &Script,
    name: &str,
) -> Result<(Option<String>, String), String> {
    let (before, drum) = (browse::effects()?, browse::buffer("drum.wav")?);
    let asked = browse::ask_at(harness, "effect", PointerButton::Primary, |harness| {
        button(harness, name)
    })?;
    until(harness, name, || {
        Ok((browse::effects()? != before).then_some(()))
    })?;
    while_making::wait_made(harness, script)?;
    if browse::buffer("drum.wav")? == drum || !browse::kept("effect", &asked.state)? {
        return Err(format!("drum.wav is not made with {} picked", asked.item));
    }
    let on = browse::opened_on(asked.kind).ok_or("No browser was opened")?;
    Ok((on.map(|preset| preset.label), asked.item))
}

pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    let errors_before = while_making::errors(harness)?.len();
    harness.editor.error.clear();
    let kit = pattern::kit(harness, script)?;
    let kit_opens_on = opens_on(harness, "drum kit", Kind::Kit)?;

    let start = browse::effects()?;
    let (add_opens_on, added) = pick(harness, script, "+")?;
    let with_added = browse::effects()?;
    // The second one, where there is one.
    let at = 1.min(with_added.len() - 1);
    let replaced = with_added[at].clone();
    let (opens_on_replaced, picked) = pick(harness, script, &replaced)?;
    let with_picked = browse::effects()?;
    let opens_on_picked = opens_on(harness, browse::short(&picked), Kind::Effect)?;

    // One taken out, and then the rest while everything is made again.
    let mut left = vec![];
    while let Some(name) = browse::effects()?.get(at).or(browse::effects()?.first()) {
        let at = button(harness, name)?;
        harness.click(at, PointerButton::Secondary);
        left.push(browse::effects()?);
        if left.len() == 1 {
            while_making::wait_made(harness, script)?;
        }
    }
    while_making::wait_made(harness, script)?;
    let differ = dry::differ_from(&dry::wav("drum.wav")?, &dry::wav(dry::DRY)?);

    let errors = while_making::errors(harness)?.split_off(errors_before);
    let case = json!({"kit": kit, "kit_opens_on": kit_opens_on, "start": start,
        "add_opens_on": add_opens_on, "added": added, "with_added": with_added,
        "opens_on_replaced": opens_on_replaced, "picked": picked, "with_picked": with_picked,
        "opens_on_picked": opens_on_picked, "left": left, "without_differs_at": differ,
        "errors": errors, "pane_error": harness.editor.error});
    control(harness)?
        .log
        .event("amen_break_buttons", case.clone())?;
    let mut expected = start;
    expected.push(browse::short(&added).to_owned());
    let added_as_expected = with_added == expected;
    expected[at] = browse::short(&picked).to_owned();
    let picked_as_expected = with_picked == expected;
    expected.remove(at);
    if kit_opens_on.as_deref() != kit.as_str()
        || add_opens_on.is_some()
        || !added_as_expected
        || !opens_on_replaced.is_some_and(|label| label.contains(&replaced))
        || !picked_as_expected
        || opens_on_picked.as_ref() != Some(&picked)
        || left.first() != Some(&expected)
        || left.last().is_none_or(|last| !last.is_empty())
        || differ.is_some()
        || !errors.is_empty()
        || !harness.editor.error.is_empty()
    {
        return Err(format!("The buttons: {case}"));
    }
    Ok(())
}
