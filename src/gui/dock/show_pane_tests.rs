//! `repl.ui.showPane` on a layout whose Timeline tab is behind another, with an audio clip
//! in the timeline: the named tab comes to the front, Timeline draws the clip's waveform
//! and pitch, and Execution draws no timeline. Every pane closes by its tab and opens again
//! by name. An extension a cell turns on opens in the same cell. `closeAllPanes` closes
//! the panes of both trees and the script windows, and a pane shown in the same cell stays.
use super::super::{
    Pane, file,
    harness::{DEFAULT, Harness, keyboard, with_keyboard},
};
use crate::gui::voicevox_pane::voicevox_regression::{Drawn, HIDDEN_TIMELINE, drawn};
use crate::{extension::VOICEVOX, script_ui};
use eframe::egui;
use serde_json::{Value, json};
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

    show(&mut harness, "main");
    let tree = &harness.editor.layout.tree;
    let main = tree.tiles.find_pane(&Pane::Main).unwrap();
    assert!(tree.active_tiles().contains(&main));
    assert_eq!(drawn(&harness, &Pane::Timeline), None);
    // No timeline in Execution: neither its clips nor its fit button.
    assert_eq!(drawn(&harness, &Pane::Main), Some(Drawn::default()));
    assert_eq!(harness.text(FIT), None);

    let refused = script_ui::dispatch("ui.showPane", &json!({"name": "nothing"})).unwrap_err();
    assert!(
        refused.contains("timeline") && refused.contains("main"),
        "{refused}"
    );
    let disabled = json!({"name": "builtin/keyboard"});
    assert!(script_ui::dispatch("ui.showPane", &disabled).is_err());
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

#[test]
fn every_pane_closes_by_its_tab_and_opens_again_by_name() {
    let mut harness = Harness::new();
    script_ui::enable(true);
    script_ui::set_enabled_extensions(&with_keyboard());
    harness.settle(DEFAULT);
    let t = crate::i18n::t;
    let panes = [
        (t("pane_reference"), Pane::Reference, "reference"),
        ("JavaScript", Pane::Editor, "editor"),
        (t("m001"), Pane::Main, "main"),
        (t("m002"), Pane::Timeline, "timeline"),
        ("Console", Pane::Console, "console"),
        (t("pane_scope"), Pane::Scope, "scope"),
        (t("m008"), Pane::Log, "log"),
        ("keyboard", keyboard(), "builtin/keyboard"),
    ];
    for (title, pane, _) in &panes {
        harness
            .click_text(title, egui::PointerButton::Middle)
            .unwrap();
        harness.settle(DEFAULT);
        assert!(!harness.in_tree(pane), "{title} is still open");
        if *pane == Pane::Reference {
            // A closed pane stays closed when the layout is read back.
            let text = file::write(&harness.editor.layout);
            let read = file::read(&text, &with_keyboard()).unwrap();
            assert!(read.tree.tiles.find_pane(pane).is_none(), "{text}");
            assert!(
                read.tree.tiles.find_pane(&Pane::Console).is_some(),
                "{text}"
            );
        }
    }

    for (title, pane, view) in &panes {
        show(&mut harness, view);
        assert!(harness.in_tree(pane), "{title} did not open again");
    }
    script_ui::enable(false);
}

#[test]
fn an_extension_enabled_by_a_cell_opens_in_the_same_cell() {
    let mut harness = Harness::new();
    // Nothing to save to, so the shared absent directory stays absent.
    let none = || Err("no status in this test".to_owned());
    harness.editor.settings = crate::gui::settings::Settings::new(none(), none());
    script_ui::enable(true);
    harness.settle(DEFAULT);
    let scope = "builtin/scope";
    let call = |api, input: Value| script_ui::dispatch(api, &input);
    call("ui.enableExtension", json!({"view": scope})).unwrap();
    call(
        "ui.openExtension",
        json!({"view": scope, "instance": "probe"}),
    )
    .unwrap();
    call("ui.showPane", json!({"name": scope})).unwrap();
    harness.settle(DEFAULT);
    let named = Pane::ExtensionInstance {
        name: scope.into(),
        id: "probe".into(),
    };
    assert!(harness.in_tree(&named));
    assert!(harness.in_tree(&Pane::Extension(scope.into())));
    assert!(
        harness
            .editor
            .layout
            .extensions
            .iter()
            .any(|name| name == scope)
    );
    script_ui::enable(false);
}

#[test]
fn close_all_panes_empties_both_trees_and_the_script_windows() {
    let mut harness = Harness::new();
    let none = || Err("no status in this test".to_owned());
    harness.editor.settings = crate::gui::settings::Settings::new(none(), none());
    script_ui::enable(true);
    harness.settle(DEFAULT);
    let call = |api, input: Value| script_ui::dispatch(api, &input).unwrap();
    call(
        "ui.show",
        json!({"definition": {"id": "probe", "title": "probe", "widgets": []}}),
    );
    harness.settle(DEFAULT);
    let layout = &mut harness.editor.layout;
    layout.float(layout.tree.tiles.find_pane(&Pane::Log).unwrap());
    harness.settle(DEFAULT);
    assert!(!harness.editor.layout.floating.is_empty());

    call("ui.closeAllPanes", json!({}));
    harness.settle(DEFAULT);
    let layout = &harness.editor.layout;
    assert!(layout.tree.tiles.iter().next().is_none() && layout.floating.is_empty());
    assert_eq!(
        call("ui.poll", json!({"id": "probe"}))["open"],
        json!(false)
    );

    call("ui.closeAllPanes", json!({}));
    call("ui.showPane", json!({"name": "editor"}));
    harness.settle(DEFAULT);
    assert_eq!(harness.editor.layout.tree.tiles.iter().count(), 2);
    assert!(harness.in_tree(&Pane::Editor));
    script_ui::enable(false);
}
