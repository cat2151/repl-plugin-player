//! The VOICEVOX singers, with the caret cell's singer shown chosen. A click hands the app
//! the cell rewritten to name the clicked singer, and shows that singer as the mascot while
//! the mascot pane is in the layout.
mod catalog;
mod cell_names;
mod character;
mod draw;
mod looks;
mod probe;

use catalog::Catalog;
use cell_names::Names;
use draw::{Named, Voices};
use eframe::egui;
use looks::MascotLooks;
use repl_extension_api::{voicevox::Edit, Frame};
use voicevox_voices::Voice;

pub(super) fn show(ui: &mut egui::Ui, frame: &Frame) {
    let Some(pane) = &frame.voicevox else {
        ui.spinner();
        return;
    };
    let catalog = catalog::catalog();
    let names = cell_names::read(pane.cell);
    let psd_file_names = looks::with(|looks| looks.psd_file_names());
    let with_look = match (&catalog, &psd_file_names) {
        (Catalog::Ready(list), Some(psd_file_names)) => looks::with_look(psd_file_names, list),
        _ => Vec::new(),
    };
    let voices = match &catalog {
        Catalog::Loading => Voices::Loading,
        Catalog::Ready(list) => Voices::Ready(list),
        Catalog::Failed(error) => Voices::Failed(error),
    };
    let named = Named {
        character: names.character.as_ref().map(|name| name.text.as_str()),
        style: names.style.as_ref().map(|name| name.text.as_str()),
        with_look: &with_look,
    };
    let (Some(style_id), Catalog::Ready(list)) = (draw::draw(ui, voices, &named), &catalog) else {
        return;
    };
    let shown = crate::mascot::shown();
    let edit =
        looks::with(|looks| click(looks, shown, list, &names, pane.cell, pane.caret, style_id));
    if edit.is_some() {
        pane.edit.set(edit);
    }
}

/// The cell rewritten to name the singer of `style_id`, showing that singer as the mascot
/// when `mascot_shown`. `None` when the cell names no singer.
fn click(
    looks: &mut MascotLooks,
    mascot_shown: bool,
    voices: &[Voice],
    names: &Names,
    cell: &str,
    caret: usize,
    style_id: u32,
) -> Option<Edit> {
    let voice = voices.iter().find(|voice| voice.style_id == style_id)?;
    let (cell, caret) = cell_names::rewrite(cell, caret, names, &voice.name, &voice.style_name)?;
    if let (true, Some(from)) = (mascot_shown, &names.character) {
        looks.change_character(&from.text, &voice.name);
    }
    Some(Edit { cell, caret })
}
