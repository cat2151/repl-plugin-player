//! The extensions this repository holds. The app and this DLL are built in one
//! workspace, so both sides share the same `egui` and pass `egui::Ui` directly.
use eframe::egui;
use repl_extension_api::{Extension, List};

mod audio_comparison;
mod audio_input;
mod breakbeat;
mod cat_smf_editor;
mod event_list;
mod gain_delta;
mod keyboard;
mod lissajous;
mod lissajous_overlay;
#[cfg(windows)]
mod mascot;
mod note_flow;
mod pattern_card;
mod pattern_list;
mod pattern_sequencer;
mod scope;
mod signal_graph;
mod song;
mod spectrogram;
mod spectrum;
mod spectrum_comparison;
mod step_sequencer;
mod track_overview;
mod track_scales;
mod voicevox;

const _: List = repl_extensions_v32;

#[no_mangle]
pub fn repl_extensions_v32() -> &'static [Extension] {
    &[
        Extension {
            name: "keyboard",
            show: keyboard::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "scope",
            show: scope::show,
            audio: true,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "note-flow",
            show: note_flow::show,
            audio: false,
            clips: true,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "track-scales",
            show: track_scales::show,
            audio: false,
            clips: false,
            tracks: true,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "track-overview",
            show: track_overview::show,
            audio: false,
            clips: false,
            tracks: true,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "spectrum",
            show: spectrum::show,
            audio: true,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "lissajous",
            show: lissajous::show,
            audio: true,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "spectrogram",
            show: spectrogram::show,
            audio: true,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "signal-graph",
            show: signal_graph::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "spectrum-overlay",
            show: spectrum_comparison::show_overlay,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "spectrum-delta",
            show: spectrum_comparison::show_delta,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "lissajous-overlay",
            show: lissajous_overlay::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "gain-delta",
            show: gain_delta::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "event-list",
            show: event_list::show,
            audio: false,
            clips: true,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        #[cfg(windows)]
        Extension {
            name: "mascot",
            show: mascot::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: Some(mascot::update),
            exit: Some(mascot::exit),
        },
        Extension {
            name: "step-sequencer",
            show: step_sequencer::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: true,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "voicevox",
            show: voicevox::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "pattern-list",
            show: pattern_list::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: true,
            update: None,
            exit: None,
        },
        Extension {
            name: "song",
            show: song::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: true,
            update: None,
            exit: None,
        },
        Extension {
            name: "pattern-sequencer",
            show: pattern_sequencer::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
        Extension {
            name: "breakbeat",
            show: breakbeat::show,
            audio: false,
            clips: false,
            tracks: false,
            step_sequencer: false,
            pattern_song: false,
            update: None,
            exit: None,
        },
    ]
}

/// A tall list in a `ScrollArea` with the id salt `"repl_keyboard_probe"`. Only the app's
/// tests draw it, to see that the app reads the scroll state this DLL stores.
#[no_mangle]
pub fn repl_keyboard_probe_scroll(ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .id_salt("repl_keyboard_probe")
        .max_height(100.0)
        .show(ui, |ui| {
            for row in 0..100 {
                ui.label(row.to_string());
            }
        });
}
