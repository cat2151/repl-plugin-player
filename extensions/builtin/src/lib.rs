//! The extensions this repository holds. The app and this DLL are built in one
//! workspace, so both sides share the same `egui` and pass `egui::Ui` directly.
use eframe::egui;
use repl_extension_api::{Extension, List};

mod audio_comparison;
mod audio_input;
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
mod scope;
mod signal_graph;
mod song;
mod spectrogram;
mod spectrum;
mod spectrum_comparison;
mod step_sequencer;
mod track_scales;
mod voicevox;

const _: List = repl_extensions_v25;

#[no_mangle]
pub fn repl_extensions_v25() -> &'static [Extension] {
    &[
        Extension {
            name: "keyboard",
            show: keyboard::show,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "scope",
            show: scope::show,
            audio: true,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "note-flow",
            show: note_flow::show,
            audio: false,
            clips: true,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "track-scales",
            show: track_scales::show,
            audio: false,
            clips: false,
            track_pitches: true,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "spectrum",
            show: spectrum::show,
            audio: true,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "lissajous",
            show: lissajous::show,
            audio: true,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "spectrogram",
            show: spectrogram::show,
            audio: true,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "signal-graph",
            show: signal_graph::show,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "spectrum-overlay",
            show: spectrum_comparison::show_overlay,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "spectrum-delta",
            show: spectrum_comparison::show_delta,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "lissajous-overlay",
            show: lissajous_overlay::show,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "gain-delta",
            show: gain_delta::show,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "event-list",
            show: event_list::show,
            audio: false,
            clips: true,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        #[cfg(windows)]
        Extension {
            name: "mascot",
            show: mascot::show,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "step-sequencer",
            show: step_sequencer::show,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: true,
            pattern_song: false,
        },
        Extension {
            name: "voicevox",
            show: voicevox::show,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: false,
        },
        Extension {
            name: "pattern-list",
            show: pattern_list::show,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: true,
        },
        Extension {
            name: "song",
            show: song::show,
            audio: false,
            clips: false,
            track_pitches: false,
            step_sequencer: false,
            pattern_song: true,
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
