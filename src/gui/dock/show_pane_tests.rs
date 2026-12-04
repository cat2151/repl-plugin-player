//! `repl.ui.showPane` on a layout whose Timeline tab is behind another, with an audio clip
//! in the timeline: the named tab comes to the front, Timeline draws the clip's waveform
//! and pitch, and Execution draws no timeline.
use super::super::{
    file,
    harness::{Harness, DEFAULT},
    voicevox_regression::{drawn, Drawn, HIDDEN_TIMELINE},
    Pane,
};
use crate::{extension::VOICEVOX, script_ui};
use eframe::egui;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// The timeline's zoom-to-fit button, drawn only where the timeline is.
const FIT: &str = "↔";

/// A sine at 440 Hz, so the timeline has a waveform and a pitch to draw.
fn sung_wav(path: &std::path::Path) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for frame in 0..96_000 {
        let phase = std::f64::consts::TAU * 440.0 * f64::from(frame) / 48_000.0;
        writer.write_sample((phase.sin() * 8000.0) as i16).unwrap();
    }
    writer.finalize().unwrap();
}

fn timeline(path: &std::path::Path) -> Value {
    json!({"sampleRate": 48000, "state": {"tempo": 120},
        "tracks": [{"trackIndex": 0, "trackId": "t0", "nodes": [], "clips": [
            {"clipId": "track_0::clip_1", "clipType": "audio", "filepath": path,
             "positionSamples": 0, "durationSamples": 96000, "sourceOffsetSamples": 0}]}],
        "view": {"tempos": [], "signatures": [{"seconds": 0, "numerator": 4, "denominator": 4}],
            "tracks": [{"trackId": "t0", "clips": []}]}})
}

fn show(harness: &mut Harness, name: &str) {
    script_ui::dispatch("ui.showPane", &json!({"name": name})).unwrap();
    harness.settle(DEFAULT);
}

/// Frames until the Timeline tab draws a waveform and its pitch.
fn drawn_timeline(harness: &mut Harness) -> Option<Drawn> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        harness.frame(DEFAULT, vec![]);
        let shown = drawn(harness, &Pane::Timeline);
        if shown
            .as_ref()
            .is_some_and(|d| d.waveforms > 0 && d.pitch_lines > 0)
            || Instant::now() > deadline
        {
            return shown;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn show_pane_brings_the_hidden_timeline_and_execution_to_the_front() {
    let path = std::env::temp_dir().join(format!("rpp-show-pane-{}.wav", std::process::id()));
    sung_wav(&path);
    let enabled = [VOICEVOX.to_owned()];
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.layout = file::read(HIDDEN_TIMELINE, &enabled).unwrap();
    harness.editor.timeline = Some(timeline(&path).into());
    script_ui::enable(true);
    harness.settle(DEFAULT);

    let tiles = &harness.editor.layout.tree.tiles;
    let tabs = |pane: &Pane| tiles.find_pane(pane).and_then(|tile| tiles.parent_of(tile));
    assert_eq!(
        tabs(&Pane::Timeline),
        tabs(&Pane::Main),
        "Timeline joins Execution's tabs"
    );
    assert_eq!(
        drawn(&harness, &Pane::Timeline),
        None,
        "VOICEVOX stays in front"
    );

    show(&mut harness, "timeline");
    let timeline = drawn_timeline(&mut harness);
    assert!(
        timeline
            .as_ref()
            .is_some_and(|d| d.waveforms > 0 && d.pitch_lines > 0),
        "{timeline:?}"
    );
    assert!(harness.text(FIT).is_some());

    show(&mut harness, "execution");
    let tree = &harness.editor.layout.tree;
    let main = tree.tiles.find_pane(&Pane::Main).unwrap();
    assert!(tree.active_tiles().contains(&main));
    assert_eq!(drawn(&harness, &Pane::Timeline), None);
    // No timeline in Execution: neither its clips nor its fit button.
    assert_eq!(drawn(&harness, &Pane::Main), Some(Drawn::default()));
    assert_eq!(harness.text(FIT), None);

    let refused = script_ui::dispatch("ui.showPane", &json!({"name": "console"})).unwrap_err();
    assert!(
        refused.contains("timeline") && refused.contains("execution"),
        "{refused}"
    );
    script_ui::enable(false);
    // Without the GUI the cell goes on, and no pane is asked for.
    assert_eq!(
        script_ui::dispatch("ui.showPane", &json!({"name": "timeline"})),
        Ok(Value::Null)
    );
    assert_eq!(script_ui::take_shown_pane(), None);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn show_pane_brings_up_the_window_of_a_floating_timeline() {
    let mut harness = Harness::new();
    harness.settle(DEFAULT);
    harness.float(&Pane::Timeline).unwrap();
    assert!(!harness.in_tree(&Pane::Timeline));
    // The window gets a viewport of its own, as under eframe: commands sent to an
    // embedded window's viewport are dropped.
    harness.ctx.set_embed_viewports(false);
    egui::Context::set_immediate_viewport_renderer(|ctx, viewport| {
        let id = viewport.ids.this;
        let input = egui::RawInput {
            viewport_id: id,
            viewports: std::iter::once((id, egui::ViewportInfo::default())).collect(),
            ..Default::default()
        };
        let mut contents = viewport.viewport_ui_cb;
        let output = ctx.run_ui(input, |ui| contents(ui));
        output.drop_without_applying_deltas();
    });
    harness.settle(DEFAULT);
    let id = Pane::Timeline.viewport();
    harness.commands.clear();
    harness.editor.layout.show_pane("timeline");
    harness.frame(DEFAULT, vec![]);
    let focus = (id, egui::ViewportCommand::Focus);
    assert!(harness.commands.contains(&focus), "{:?}", harness.commands);
    assert_eq!(harness.editor.layout.floating_panes(), [Pane::Timeline]);
}
