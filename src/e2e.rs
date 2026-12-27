#[path = "../patches/uapmd/script-api/state_regression.rs"]
mod state_load;

use crate::{control::Control, e2e_script::Script, log};
use serde_json::json;
use std::time::{Duration, Instant};

/// The instance id of the instrument on track 0, from the case's `instrument` cell.
pub(crate) fn instrument(app: &mut Control, script: &Script) -> Result<i64, String> {
    let id = app.eval(script.cell("instrument")?, "E2E: instrument on track 0")?;
    id.parse::<f64>()
        .ok()
        .filter(|id| *id >= 0.0 && id.fract() == 0.0)
        .map(|id| id as i64)
        .ok_or_else(|| format!("No instrument on track 0: {id}"))
}

/// A state file for a catalog patch, as a stand-in player offers it: cmrt makes
/// it, also for Dexed, which the app itself only gives a patch directly.
pub(crate) fn patch_state_file(plugin_id: &str, patch: &str) -> Result<std::path::PathBuf, String> {
    let reference = crate::patch_state::patch_reference("CLAP", plugin_id, patch)?;
    let crate::patch_reference::Source::Catalog { path, .. } = &reference.source else {
        return Err(format!("{patch} is not a catalog patch"));
    };
    let bundle = std::path::Path::new(&reference.plugin.bundle_path);
    let state = cmrt_patches::prepare_catalog_clap_patch_state(plugin_id, bundle, path)
        .map_err(|e| e.to_string())?;
    let name = format!("repl-e2e-patch-state-{}.bin", std::process::id());
    let file = std::env::temp_dir().join(name);
    std::fs::write(&file, state).map_err(|e| e.to_string())?;
    Ok(file)
}

/// Cases whose checks are Rust; their JS is cells of `<case>.js` looked up by title.
/// Every other case runs its `.js` file cell by cell.
fn rust_case(case: &str) -> bool {
    [
        "missing",
        "close-preparing",
        "close-creating",
        "timeline-view",
        "piano-roll-cut-paste",
        "scope",
        "scope-master",
        "scope-load",
        "scope-panes",
        "scope-delay",
        "note-flow-panes",
        "event-list",
        "step-sequencer",
        "step-sequencer-pane",
        "pattern-list",
        "pattern-sequencer",
        "pattern-flow",
        "song",
        "cat-smf-editor-source",
        "song-wav",
        "timeline-refresh",
        "track-load",
        "mascot-pane",
        "track-overview",
        "spectrum-panes",
        "lissajous-panes",
        "spectrogram-panes",
        "partial-run",
        "snippets",
        "tutorials",
        "script-ui",
        "patch-browse",
        "browser-change",
        "patch-select-time",
        "state-load",
        "dock",
        "dock-script-ui",
        "dock-plugin-ui",
        "keys",
        "arpeggiator-pane",
        "arpeggiator-realtime-pane",
        "arpeggiator-visualizers",
        "voicevox-voice-pane",
        "amen-break",
        "amen-break-overlap",
        "amen-break-flow",
        "amen-break-arrange",
    ]
    .contains(&case)
}

pub fn run(case: &str, silent_output: bool) -> Result<(), String> {
    let rust = rust_case(case);
    let script = Script::load(
        match case {
            "scope-load" => "scope",
            "amen-break-overlap" | "amen-break-flow" | "amen-break-arrange" => "amen-break",
            _ => case,
        },
        !rust,
    )?;
    let log = log::Log::new()?;
    let _frames = crate::frame_monitor::start(&log.path);
    let mut app = Control::open(log, &script.init, silent_output)?;
    let mut result = (|| {
        if case == "close-preparing" {
            return Ok(());
        }
        while !app.ready {
            crate::frame_monitor::beat();
            if let Err(error) = app.poll() {
                if case == "missing" && error == crate::i18n::t("install_cli_missing") {
                    app.log
                        .event("expected_error", json!({"stage":"catalog","error":error}))?;
                    return Ok(());
                }
                return Err(error);
            }
            if case == "close-creating" && app.creation_requested() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if case == "missing" {
            return Err("Missing target unexpectedly became Ready".into());
        }
        let app = &mut app;
        match case {
            "pad-phrase" | "pad-reroll" | "pad-repeat" | "pad-start" => {
                crate::script_ui::enable(true);
                let result = script.run(app, case);
                crate::script_ui::enable(false);
                result
            }
            _ if !rust => script.run(app, case),
            "timeline-view" => crate::timeline::regression::run(app, &script),
            "piano-roll-cut-paste" => crate::piano_roll_e2e::run(app, &script),
            "step-sequencer" => crate::gui::clip_panes::step_sequencer::e2e::run(app, &script),
            "scope" => crate::scope_e2e::run(app, &script),
            "scope-master" => crate::scope_e2e::run_master(app, &script),
            "scope-load" => crate::scope_e2e::run_load(app, &script),
            "partial-run" => crate::execution_e2e::run(app, &script),
            "snippets" => crate::snippets_e2e::run(app, &script),
            "tutorials" => crate::tutorials_e2e::run(app, &script),
            "state-load" => state_load::run(app, &script),
            "patch-browse" => crate::patch_browse_e2e::run(app, &script),
            "browser-change" => crate::browser_change_e2e::run(app, &script),
            "patch-select-time" => crate::patch_select_e2e::run(app, &script),
            "script-ui" => crate::script_ui::regression::run(app, &script),
            "dock"
            | "dock-script-ui"
            | "dock-plugin-ui"
            | "arpeggiator-pane"
            | "arpeggiator-realtime-pane"
            | "arpeggiator-visualizers"
            | "keys"
            | "scope-panes"
            | "scope-delay"
            | "note-flow-panes"
            | "event-list"
            | "step-sequencer-pane"
            | "pattern-list"
            | "pattern-sequencer"
            | "pattern-flow"
            | "song"
            | "cat-smf-editor-source"
            | "song-wav"
            | "timeline-refresh"
            | "track-load"
            | "mascot-pane"
            | "track-overview"
            | "voicevox-voice-pane"
            | "spectrum-panes"
            | "lissajous-panes"
            | "spectrogram-panes"
            | "amen-break"
            | "amen-break-overlap"
            | "amen-break-flow"
            | "amen-break-arrange" => Ok(()), // Run below with the engine by value.
            _ => Err(format!("Unhandled E2E case: {case}")),
        }
    })();
    if matches!(
        case,
        "dock"
            | "dock-script-ui"
            | "dock-plugin-ui"
            | "arpeggiator-pane"
            | "arpeggiator-realtime-pane"
            | "arpeggiator-visualizers"
            | "keys"
            | "scope-panes"
            | "scope-delay"
            | "note-flow-panes"
            | "event-list"
            | "step-sequencer-pane"
            | "pattern-list"
            | "pattern-sequencer"
            | "pattern-flow"
            | "song"
            | "cat-smf-editor-source"
            | "song-wav"
            | "timeline-refresh"
            | "track-load"
            | "mascot-pane"
            | "track-overview"
            | "voicevox-voice-pane"
            | "spectrum-panes"
            | "lissajous-panes"
            | "spectrogram-panes"
            | "amen-break"
            | "amen-break-overlap"
            | "amen-break-flow"
            | "amen-break-arrange"
    ) && result.is_ok()
    {
        let regression = match case {
            "dock" => crate::gui::dock::regression::run,
            "arpeggiator-pane" => crate::gui::arpeggiator::arpeggiator_regression::run,
            "arpeggiator-realtime-pane" => {
                crate::gui::arpeggiator::arpeggiator_realtime_regression::run
            }
            "arpeggiator-visualizers" => {
                crate::gui::arpeggiator::arpeggiator_visualizer_regression::run
            }
            "keys" => crate::gui::dock::key_regression::run,
            "scope-panes" => crate::gui::scope_panes::scope_regression::run,
            "scope-delay" => crate::gui::scope_panes::scope_regression::run_delay,
            "note-flow-panes" => crate::gui::clip_panes::note_flow_regression::run,
            "event-list" => crate::gui::clip_panes::event_list_regression::run,
            "step-sequencer-pane" => crate::gui::clip_panes::step_sequencer_regression::run,
            "pattern-list" => crate::gui::pattern_song::pattern_list_regression::run,
            "pattern-sequencer" => crate::gui::pattern_song::sequencer_regression::run,
            "pattern-flow" => crate::gui::pattern_song::sequencer_flow_regression::run,
            "song" => crate::gui::pattern_song::song_regression::run,
            "cat-smf-editor-source" => crate::gui::pattern_song::source_regression::run,
            "song-wav" => crate::gui::dock::gui_cells::run,
            "timeline-refresh" => crate::gui::dock::timeline_refresh_regression::run,
            "track-load" => crate::gui::performance::regression::run,
            "mascot-pane" => crate::gui::mascot::mascot_regression::run,
            "track-overview" => crate::gui::track_overview::track_overview_regression::run,
            "voicevox-voice-pane" => crate::gui::voicevox_pane::voicevox_regression::run,
            "spectrum-panes" => crate::gui::scope_panes::spectrum_regression::run,
            "lissajous-panes" => crate::gui::scope_panes::lissajous_regression::run,
            "spectrogram-panes" => crate::gui::scope_panes::spectrogram_regression::run,
            "amen-break" => crate::gui::breakbeat::breakbeat_regression::run,
            "amen-break-overlap" => crate::gui::breakbeat::breakbeat_regression::run_overlap,
            "amen-break-flow" => crate::gui::breakbeat::breakbeat_regression::run_flow,
            "amen-break-arrange" => crate::gui::breakbeat::breakbeat_regression::run_arrange,
            "dock-plugin-ui" => crate::gui::dock::plugin_ui_regression::run,
            _ => crate::gui::dock::script_regression::run,
        };
        let (returned, dock) = regression(app, &script);
        app = returned;
        result = dock;
    }
    if let Err(error) = &result {
        app.log
            .event("error", json!({"stage":"E2E","error":error}))?;
    }
    let closed = app.close();
    if case == "mascot-pane" {
        // The native engine can keep the test WAV open until it closes.
        crate::gui::mascot::mascot_regression::cleanup_fixture()
            .map_err(|error| error.to_string())?;
    }
    closed?;
    if result.is_ok() {
        app.log
            .event("e2e_pass", json!({"case":case,"cleanup":"complete"}))?;
    }
    result
}

pub(crate) fn wait_stopped(app: &mut Control) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(10);
    while app.stopping {
        app.poll()?;
        if Instant::now() > until {
            return Err("Engine stop timed out".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}
