//! The Step Sequencer's rows are the notes of the kit on the pattern's track, named as the
//! catalog names them, and the pitches the pattern holds besides.
use super::{CASE, cell, pattern};
use crate::e2e_script::Script;
use crate::gui::dock::{
    e2e_engine::{control, listen},
    harness::Harness,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The catalog's `notes` of the kit whose patch `kit` shows.
fn notes(kit: &str) -> Result<Vec<(u8, Option<String>)>, String> {
    let kits = crate::patch_catalog::drum_kits()?;
    let found = (kits.as_array().into_iter().flatten())
        .filter(|entry| entry["patch"].as_str().is_some_and(|p| kit.contains(p)))
        .max_by_key(|entry| entry["patch"].as_str().map(str::len))
        .ok_or(format!("{kit} is not a kit of the catalog"))?;
    serde_json::from_value(found["notes"].clone()).map_err(|e| e.to_string())
}

pub(super) fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    listen(harness, 100)?;
    let kit = pattern::kit(harness, script)?;
    let notes = notes(kit.as_str().unwrap_or_default())?;
    let shown = cell(harness, script, "kit rows")?;
    // The cell's numbers are JS ones, which may come as floats.
    let pitch = |value: &Value| value.as_f64().map(|p| p as u8);
    let rows: Option<Vec<(u8, String)>> = (shown["rows"].as_array().into_iter().flatten())
        .map(|row| Some((pitch(&row[0])?, row[1].as_str()?.to_owned())))
        .collect();
    let held = (shown["held"].as_array().into_iter().flatten()).filter_map(pitch);
    let mut expected: BTreeMap<u8, String> = held.map(|p| (p, ::step_sequencer::name(p))).collect();
    for (note, name) in &notes {
        let label = name.as_ref().map_or_else(
            || ::step_sequencer::name(*note),
            |name| format!("{note} {name}"),
        );
        expected.insert(*note, label);
    }
    let expected: Vec<(u8, String)> = expected.into_iter().rev().collect();
    let drawn = (expected.iter())
        .filter(|(_, label)| !harness.text_rects(label).is_empty())
        .count();
    let case =
        json!({"case": CASE, "kit": kit, "notes": notes.len(), "rows": rows, "drawn": drawn});
    control(harness)?
        .log
        .event("amen_break_kit_rows", case.clone())?;
    let named = notes.iter().any(|(_, name)| name.is_some());
    if !named || rows.as_ref() != Some(&expected) || drawn == 0 {
        return Err(format!(
            "The rows of the kit: {case}; expected {expected:?}"
        ));
    }
    Ok(())
}
