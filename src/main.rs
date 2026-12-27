#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod browser_change_e2e;
mod buffers;
mod cat_smf_editor;
mod catalog_refresh;
mod cli;
mod config;
mod control;
mod dll_wiring;
mod e2e;
mod e2e_script;
mod effect_catalog;
mod execution;
mod execution_e2e;
mod extension;
mod external_editor;
mod frame_monitor;
mod graph_scopes;
mod gui;
mod host;
mod i18n;
mod idle_start;
mod keybinds;
mod lissajous;
mod log;
mod master_wav;
mod min_processor_state;
mod patch_browse;
mod patch_browse_e2e;
mod patch_browser;
mod patch_catalog;
mod patch_cell;
mod patch_jobs;
mod patch_select_e2e;
mod patch_state;
mod patch_timing;
mod piano_roll_e2e;
mod player_download;
mod preparation;
mod project_patches;
mod project_source;
mod recording;
mod resources;
mod retention;
mod scope;
mod scope_boundary;
mod scope_capture;
mod scope_drift;
mod scope_e2e;
#[cfg(test)]
mod scope_rate_probe;
mod scope_stream;
mod scope_trigger;
mod scope_ui;
mod scope_waveform;
mod screen_text;
mod script_api;
mod script_editor;
mod script_ui;
mod single_instance;
mod snippet_insert;
mod snippets;
mod snippets_e2e;
mod snippets_ui;
mod spectrogram;
mod spectrum;
mod status;
mod surge_home;
mod syntax_highlight;
mod timeline;
mod tutorials_e2e;
mod uapmd_host;
mod voicevox;

// cat-plugin-player's resident protocol and the types it names, from its source
// of truth. This app uses only part of them.
#[path = "../../cat-plugin-player/shared/drum_kit.rs"]
#[allow(dead_code)]
mod drum_kit;
#[cfg(test)]
#[path = "../../cat-plugin-player/shared/egui_frame.rs"]
mod egui_frame;
#[path = "../../cat-plugin-player/shared/patch_identity.rs"]
mod patch_identity;
#[path = "../../cat-plugin-player/shared/patch_reference.rs"]
#[allow(dead_code)]
mod patch_reference;
#[path = "../../cat-plugin-player/shared/resident_ipc.rs"]
#[allow(dead_code)]
mod resident_ipc;

fn main() {
    surge_home::prepare();
    let args: Vec<String> = std::env::args().collect();
    let args = match i18n::initialize(&args) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    patch_catalog::preload();
    effect_catalog::preload();
    patch_state::preload();
    project_patches::preload();
    let args = &args[1..];
    let silent_editor = args == ["--silent"];
    let result = if args.is_empty() || silent_editor {
        gui::run(silent_editor)
    } else {
        let (args, silent_output) = match args.split_last() {
            Some((last, rest)) if last == "--audible" && !rest.is_empty() => (rest, false),
            _ => (args, true),
        };
        match args {
            [mode] if mode == "--e2e" => e2e::run("sample", silent_output),
            [mode, case] if mode == "--e2e" => e2e::run(case, silent_output),
            _ => cli::run(args, silent_output),
        }
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
