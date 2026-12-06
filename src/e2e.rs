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
        "song",
        "song-wav",
        "timeline-refresh",
        "mascot-pane",
        "spectrum-panes",
        "lissajous-panes",
        "spectrogram-panes",
        "partial-run",
        "snippets",
        "tutorials",
        "script-ui",
        "patch-browse",
        "browser-change",
        "state-load",
        "dock",
        "dock-script-ui",
        "keys",
        "arpeggiator-pane",
        "arpeggiator-visualizers",
        "voicevox-voice-pane",
    ]
    .contains(&case)
}

pub fn run(case: &str, silent_output: bool) -> Result<(), String> {
    let rust = rust_case(case);
    let script = Script::load(if case == "scope-load" { "scope" } else { case }, !rust)?;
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
            "pad-reroll" => {
                crate::script_ui::enable(true);
                let result = script.run(app, case);
                crate::script_ui::enable(false);
                result
            }
            _ if !rust => script.run(app, case),
            "timeline-view" => crate::timeline::regression::run(app, &script),
            "piano-roll-cut-paste" => crate::piano_roll_e2e::run(app, &script),
            "step-sequencer" => crate::step_sequencer::e2e::run(app, &script),
            "scope" => crate::scope_e2e::run(app, &script),
            "scope-master" => crate::scope_e2e::run_master(app, &script),
            "scope-load" => crate::scope_e2e::run_load(app, &script),
            "partial-run" => crate::execution_e2e::run(app, &script),
            "snippets" => crate::snippets_e2e::run(app, &script),
            "tutorials" => crate::tutorials_e2e::run(app, &script),
            "state-load" => state_load::run(app, &script),
            "patch-browse" => crate::patch_browse_e2e::run(app, &script),
            "browser-change" => crate::browser_change_e2e::run(app, &script),
            "script-ui" => crate::script_ui::regression::run(app, &script),
            "dock"
            | "dock-script-ui"
            | "arpeggiator-pane"
            | "arpeggiator-visualizers"
            | "keys"
            | "scope-panes"
            | "scope-delay"
            | "note-flow-panes"
            | "event-list"
            | "step-sequencer-pane"
            | "pattern-list"
            | "song"
            | "song-wav"
            | "timeline-refresh"
            | "mascot-pane"
            | "voicevox-voice-pane"
            | "spectrum-panes"
            | "lissajous-panes"
            | "spectrogram-panes" => Ok(()), // Run below with the engine by value.
            _ => Err(format!("Unhandled E2E case: {case}")),
        }
    })();
    if matches!(
        case,
        "dock"
            | "dock-script-ui"
            | "arpeggiator-pane"
            | "arpeggiator-visualizers"
            | "keys"
            | "scope-panes"
            | "scope-delay"
            | "note-flow-panes"
            | "event-list"
            | "step-sequencer-pane"
            | "pattern-list"
            | "song"
            | "song-wav"
            | "timeline-refresh"
            | "mascot-pane"
            | "voicevox-voice-pane"
            | "spectrum-panes"
            | "lissajous-panes"
            | "spectrogram-panes"
    ) && result.is_ok()
    {
        let regression = match case {
            "dock" => crate::gui::dock_regression,
            "arpeggiator-pane" => crate::gui::arpeggiator_pane_regression,
            "arpeggiator-visualizers" => crate::gui::arpeggiator_visualizers_regression,
            "keys" => crate::gui::keys_regression,
            "scope-panes" => crate::gui::scope_panes_regression,
            "scope-delay" => crate::gui::scope_delay_regression,
            "note-flow-panes" => crate::gui::note_flow_panes_regression,
            "event-list" => crate::gui::event_list_regression,
            "step-sequencer-pane" => crate::gui::dock::step_sequencer_regression::run,
            "pattern-list" => crate::gui::pattern_song::pattern_list_regression::run,
            "song" => crate::gui::pattern_song::song_regression::run,
            "song-wav" => crate::gui::dock::gui_cells::run,
            "timeline-refresh" => crate::gui::dock::timeline_refresh_regression::run,
            "mascot-pane" => crate::gui::dock::mascot_regression::run,
            "voicevox-voice-pane" => crate::gui::dock::voicevox_regression::run,
            "spectrum-panes" => crate::gui::spectrum_panes_regression,
            "lissajous-panes" => crate::gui::lissajous_panes_regression,
            "spectrogram-panes" => crate::gui::spectrogram_panes_regression,
            _ => crate::gui::dock_script_ui_regression,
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
        crate::gui::dock::mascot_regression::cleanup_fixture()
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
