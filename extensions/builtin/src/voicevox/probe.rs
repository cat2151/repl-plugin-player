//! Functions only the app's checks call, so the checks of this DLL live in the app.
//! A list of singers is passed as `None` while loading, else as the list or the error.
use super::catalog::{self, Catalog};
use super::{cell_names, character, draw, looks, MascotLooks};
use eframe::egui;
use repl_extension_api::voicevox::Edit;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use voicevox_voices::Voice;

type Listed = Option<Result<Arc<[Voice]>, String>>;

fn listed(catalog: Catalog) -> Listed {
    match catalog {
        Catalog::Loading => None,
        Catalog::Ready(list) => Some(Ok(list)),
        Catalog::Failed(error) => Some(Err(error)),
    }
}

/// Draws the singers with the cell's names; the style id clicked.
#[no_mangle]
pub fn repl_voicevox_draw_probe(
    ui: &mut egui::Ui,
    voices: Option<Result<&[Voice], &str>>,
    character: Option<&str>,
    style: Option<&str>,
    with_look: &[&str],
) -> Option<u32> {
    let voices = match voices {
        None => draw::Voices::Loading,
        Some(Ok(list)) => draw::Voices::Ready(list),
        Some(Err(error)) => draw::Voices::Failed(error),
    };
    let named = draw::Named {
        character,
        style,
        with_look,
    };
    draw::draw(ui, voices, &named)
}

/// The `character` and `style` `cell` names.
#[no_mangle]
pub fn repl_voicevox_names(cell: &str) -> (Option<String>, Option<String>) {
    let names = cell_names::read(cell);
    let text = |name: Option<cell_names::Name>| name.map(|name| name.text);
    (text(names.character), text(names.style))
}

/// `cell` naming `character` and `style` where it named a singer, and the caret moved.
#[no_mangle]
pub fn repl_voicevox_rewrite(
    cell: &str,
    caret: usize,
    character: &str,
    style: &str,
) -> Option<(String, usize)> {
    cell_names::rewrite(cell, caret, &cell_names::read(cell), character, style)
}

/// The look shown for `singer` among `psd_file_names`.
#[no_mangle]
pub fn repl_voicevox_look(psd_file_names: &[String], singer: &str) -> String {
    character::look(psd_file_names, singer).to_owned()
}

/// Whether the list is fetched now, given what is held.
#[no_mangle]
pub fn repl_voicevox_due(held: Listed, fetching: bool, since_failure: Option<Duration>) -> bool {
    let catalog = match held {
        None => Catalog::Loading,
        Some(Ok(list)) => Catalog::Ready(list),
        Some(Err(error)) => Catalog::Failed(error),
    };
    catalog::due(&catalog, fetching, since_failure)
}

/// The retry interval of a failed fetch.
#[no_mangle]
pub fn repl_voicevox_retry() -> Duration {
    catalog::RETRY
}

/// Holds `voices` as the pane's list, as if an engine had answered with them.
#[no_mangle]
pub fn repl_voicevox_hold(voices: Vec<Voice>) {
    catalog::hold(voices);
}

/// The pane's list held now, without starting a fetch.
#[no_mangle]
pub fn repl_voicevox_catalog() -> Listed {
    listed(catalog::held())
}

/// The singers of the engine at `engine`, as the pane fetches them.
#[no_mangle]
pub fn repl_voicevox_fetch(engine: &str) -> Result<Vec<Voice>, String> {
    catalog::fetch(engine)
}

/// A click on `style_id` in the pane for `cell`, with the looks of the mascot server at
/// `address` and the mascot pane in the layout when `mascot_shown`.
#[no_mangle]
pub fn repl_voicevox_click_probe(
    address: SocketAddr,
    mascot_shown: bool,
    voices: &[Voice],
    cell: &str,
    caret: usize,
    style_id: u32,
) -> Option<Edit> {
    let names = cell_names::read(cell);
    let mut looks = MascotLooks::at(address);
    super::click(
        &mut looks,
        mascot_shown,
        voices,
        &names,
        cell,
        caret,
        style_id,
    )
}

/// The singers of `voices` the mascot server at `address` has a look of.
#[no_mangle]
pub fn repl_voicevox_with_look(
    address: SocketAddr,
    voices: &[Voice],
) -> Result<Vec<String>, String> {
    let names = mascot_render_client::mascot_render_server_psd_file_names_at(address)
        .map_err(|error| format!("{error:#}"))?;
    Ok(looks::with_look(&names, voices)
        .into_iter()
        .map(str::to_owned)
        .collect())
}

/// The pane asks the mascot server at `address` for its looks from now on.
#[no_mangle]
pub fn repl_voicevox_looks_at(address: SocketAddr) {
    looks::ask(address);
}
