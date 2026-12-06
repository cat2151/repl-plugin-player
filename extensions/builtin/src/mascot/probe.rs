//! Functions only the app's checks call, so the checks of this DLL live in the app.
use super::playback::{self, server, vocals};
use super::{feed::Frame, Portrait};
use eframe::egui::{self, Rect, TextureHandle};
use repl_extension_api::tracks::Tracks;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Child;

/// Sends the playback to `address` from now on, without starting a server.
#[no_mangle]
pub fn repl_mascot_send_to(address: SocketAddr) {
    playback::send_to(address);
}

/// The singers the Signal Graph shows now, by track id.
#[no_mangle]
pub fn repl_mascot_input_singers() -> HashMap<String, String> {
    playback::input_singers()
}

/// The singers of `tracks`, with `singers` as the characters of their phrases.
#[no_mangle]
pub fn repl_mascot_input_singers_of(
    tracks: &Tracks,
    singers: &[(PathBuf, String)],
) -> HashMap<String, String> {
    let cache = vocals::Cache::default();
    for (path, character) in singers {
        let singing = vocals::Singing {
            character: character.clone(),
            intervals: vec![],
        };
        cache.lock().unwrap().insert(path.clone(), Some(singing));
    }
    vocals::input_singers(tracks, &cache)
}

/// The mascot flag of cat-smf-editor's `status.json` text.
#[no_mangle]
pub fn repl_mascot_reads_enabled(status: &str) -> io::Result<bool> {
    server::parse_enabled(status.as_bytes())
}

/// Where the server executable is looked for, in order.
#[no_mangle]
pub fn repl_mascot_server_candidates(editor: &Path, search_path: Option<&OsStr>) -> Vec<PathBuf> {
    server::candidates(editor, search_path)
}

/// One way to start the server: whether one is healthy, and how to launch it.
pub type EnsureStarted<'a> = dyn FnMut(&mut dyn FnMut() -> bool, &mut dyn FnMut() -> io::Result<Child>) -> io::Result<()>
    + 'a;

/// Calls `run` with the start of one server owner, which is dropped when `run` returns.
#[no_mangle]
pub fn repl_mascot_server_probe(run: &mut dyn FnMut(&mut EnsureStarted)) {
    let mut server = server::Server::default();
    run(&mut |healthy, launch| server.ensure_started(healthy, launch));
}

/// Whether a portrait of `frame` in `texture` matches `character`; paints its crop into
/// `bounds` when it does.
#[no_mangle]
pub fn repl_mascot_portrait_probe(
    ui: &egui::Ui,
    frame: Frame,
    texture: TextureHandle,
    character: &str,
    bounds: Rect,
) -> bool {
    let portrait = Portrait {
        frame: std::sync::Arc::new(frame),
        texture,
    };
    let matches = portrait.matches(character);
    if matches {
        portrait.paint_crop(ui, bounds);
    }
    matches
}
