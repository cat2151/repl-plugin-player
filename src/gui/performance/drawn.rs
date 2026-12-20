//! What a headless frame drew of the load bars, and the settings' switch for them, for the
//! unit tests and the E2E.
use super::meters::{AVG, MAX, RED, WIDTH};
use crate::{
    gui::dock::{
        Pane,
        harness::{DEFAULT, Harness},
    },
    keybinds::{self, Command},
};
use eframe::egui::{Color32, PointerButton, Rect, Shape};

/// The pane with the run count.
pub(super) fn pane(harness: &Harness) -> Result<Rect, String> {
    let tiles = &harness.editor.layout.tree.tiles;
    (tiles.find_pane(&Pane::Main))
        .and_then(|id| tiles.rect(id))
        .ok_or("The Execution pane is not drawn".into())
}

/// The row named `name`. The timeline draws the same names outside the pane.
pub(super) fn row(harness: &Harness, name: &str) -> Result<Option<Rect>, String> {
    let pane = pane(harness)?;
    Ok((harness.text_rects(name).into_iter()).find(|rect| pane.contains(rect.center())))
}

/// Every part of a load bar drawn anywhere.
pub(super) fn bars(harness: &Harness) -> Vec<(Color32, Rect)> {
    (harness.shapes().iter())
        .filter_map(|shape| match &shape.shape {
            Shape::Rect(rect) if [AVG, MAX, RED].contains(&rect.fill) => {
                Some((rect.fill, rect.rect))
            }
            _ => None,
        })
        .collect()
}

/// The filled parts of `name`'s bar, left to right.
pub(super) fn parts(harness: &Harness, name: &str) -> Result<Vec<(Color32, Rect)>, String> {
    let label = row(harness, name)?.ok_or(format!("{name} is not drawn"))?;
    let mut parts: Vec<_> = bars(harness)
        .into_iter()
        .filter(|(_, rect)| label.y_range().contains(rect.center().y))
        .collect();
    parts.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    Ok(parts)
}

/// The color of each part and its percentage of the whole bar.
pub(super) fn shares(parts: &[(Color32, Rect)]) -> Vec<(Color32, i32)> {
    (parts.iter())
        .map(|(color, rect)| (*color, (rect.width() / WIDTH * 100.0).round() as i32))
        .collect()
}

fn press(harness: &mut Harness, key: &str) -> Result<(), String> {
    for pressed in [true, false] {
        let event = keybinds::key_event(key, pressed).ok_or(format!("{key} is not a key"))?;
        harness.frame(DEFAULT, vec![event]);
    }
    harness.settle(DEFAULT);
    Ok(())
}

/// Opens the settings, clicks `choice` in the row of the track loads, and closes them.
pub(super) fn choose(harness: &mut Harness, choice: &str) -> Result<(), String> {
    press(harness, keybinds::text(Command::Settings))?;
    let label = crate::i18n::t("settings_track_load");
    let row = harness.text(label).ok_or(format!("{label} is not drawn"))?;
    // Other rows have the same choices.
    let choice = (harness.text_rects(crate::i18n::t(choice)).into_iter())
        .find(|rect| row.y_range().contains(rect.center().y) && rect.left() > row.right())
        .ok_or(format!("{choice} is not drawn"))?;
    harness.click(choice.center(), PointerButton::Primary);
    press(harness, "Escape")?;
    match harness.text(label) {
        Some(_) => Err("The settings are still open".into()),
        None => Ok(()),
    }
}
