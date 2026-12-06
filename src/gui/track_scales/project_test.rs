//! Read-only check of the pane against a local .uapmdz chosen for development.
use crate::gui::dock::{file, harness::Harness, Pane};
use crate::{
    control::{Control, INIT},
    e2e_script::Script,
    extension::TRACK_SCALES,
    log::Log,
};
use eframe::egui::{self, Event};
use serde_json::json;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

fn drawn_text(harness: &Harness) -> Vec<&str> {
    fn collect<'a>(shape: &'a egui::Shape, labels: &mut Vec<&'a str>) {
        match shape {
            egui::Shape::Text(text) => labels.push(text.galley.text()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, labels);
                }
            }
            _ => {}
        }
    }
    let mut labels = Vec::new();
    for shape in harness.shapes() {
        collect(&shape.shape, &mut labels);
    }
    labels
}

fn drum_hint() -> &'static str {
    if crate::i18n::language() == "ja" {
        "Drum（Ch.10から推定）"
    } else {
        "Drum (inferred from Ch.10)"
    }
}

fn project_heading() -> &'static str {
    if crate::i18n::language() == "ja" {
        "全トラック"
    } else {
        "Project scales"
    }
}

#[test]
#[ignore = "Set RPP_TRACK_SCALES_PROJECT to a local .uapmdz before running"]
fn track_scales_from_project_archive() -> Result<(), String> {
    let path = std::env::var("RPP_TRACK_SCALES_PROJECT").map_err(|err| err.to_string())?;
    let script = Script::load("track-scales-project", true)?;
    crate::surge_home::prepare();
    let log = Log::new()?;
    let _frames = crate::frame_monitor::start(&log.path);
    let mut app = Control::open(log, INIT, true)?;
    let result: Result<(), String> = (|| {
        let until = Instant::now() + Duration::from_secs(30);
        while !app.ready {
            if Instant::now() >= until {
                return Err("The engine did not become ready".into());
            }
            crate::frame_monitor::beat();
            app.pump_cli_messages()?;
            app.poll()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        app.run(&script.call("load project", &json!({ "path": path }))?)?;
        let snapshot = app.read_timeline()?;
        let view = crate::timeline::projection::project(&snapshot);
        let enabled = [TRACK_SCALES.to_owned()];
        let mut harness = Harness::with_extensions(&enabled);
        harness.editor.layout = file::read("[root]\nview = 'builtin/track-scales'", &enabled)?;
        harness.editor.timeline = Some(snapshot.into());
        if !harness.in_tree(&Pane::Extension(TRACK_SCALES.into())) {
            return Err("The pane is not in the tree".into());
        }
        harness
            .ctx
            .all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let size = egui::vec2(1000.0, (view.tracks.len() as f32 * 25.0 + 300.0).max(500.0));
        harness.settle(size);
        let mut melodic = None;
        let mut percussion = None;
        for track in &view.tracks {
            let label = crate::gui::clip_panes::track_label(track.index);
            let row = harness
                .text(&label)
                .or_else(|| harness.text(&format!("{label} (Bass)")))
                .ok_or_else(|| format!("Missing {label}"))?;
            let notes = crate::gui::clip_panes::notes(&view, &track.id).len();
            let drums = crate::gui::clip_panes::is_drum_track(&view, &track.id);
            println!("{label}: {notes} notes, drums: {drums}");
            if notes > 0 && !drums && melodic.is_none() {
                melodic = Some(row);
            }
            if drums && percussion.is_none() {
                percussion = Some(row);
            }
        }
        let heading = project_heading();
        let project = harness.text(heading).ok_or("Missing project scales")?;
        let first = drawn_text(&harness)
            .into_iter()
            .skip_while(|&text| text != heading)
            .nth(1)
            .filter(|text| *text == "—" || text.ends_with(" major") || text.ends_with(" minor"))
            .ok_or("Missing project scale summary")?;
        println!("First project candidate: {first}");
        harness.frame(size, vec![Event::PointerMoved(project.center())]);
        harness.settle(size);
        if !drawn_text(&harness).iter().any(|text| text.ends_with('%')) {
            return Err("Hovering the project row shows no fit".into());
        }
        for text in drawn_text(&harness)
            .into_iter()
            .filter(|text| text.contains(" · "))
        {
            println!("{text}");
        }
        if harness.text(drum_hint()).is_some() {
            return Err("The drum hint is shown without hovering a percussion row".into());
        }
        if let Some(row) = percussion {
            if !harness
                .text_rects("-")
                .iter()
                .any(|dash| row.y_range().contains(dash.center().y))
            {
                return Err("The percussion row shows no dash".into());
            }
            harness.frame(size, vec![Event::PointerMoved(row.center())]);
            harness.settle(size);
            if harness.text(drum_hint()).is_none() {
                return Err("Hovering the percussion row shows no drum hint".into());
            }
        }
        let row = melodic.ok_or("The project has no track with melodic notes")?;
        harness.frame(size, vec![Event::PointerMoved(row.center())]);
        harness.settle(size);
        if !drawn_text(&harness).iter().any(|text| text.ends_with('%')) {
            return Err("Hovering a melodic row shows no fit".into());
        }
        harness.frame(size, vec![Event::PointerGone]);
        harness.settle(size);
        let baseline: BTreeSet<_> = drawn_text(&harness)
            .into_iter()
            .map(str::to_owned)
            .collect();
        app.run(&script.call("play project", &json!({}))?)?;
        let mut chords = BTreeSet::new();
        let mut project_chords = BTreeSet::new();
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            crate::frame_monitor::beat();
            app.pump_cli_messages()?;
            app.poll()?;
            harness.editor.timeline = Some(app.read_snapshot(false)?);
            harness.editor.timeline_at = Instant::now();
            harness.frame(size, vec![]);
            for label in drawn_text(&harness)
                .into_iter()
                .filter(|text| !baseline.contains(*text))
            {
                if harness
                    .text_rects(label)
                    .iter()
                    .any(|rect| project.y_range().contains(rect.center().y))
                {
                    project_chords.insert(label.to_owned());
                }
                chords.insert(label.to_owned());
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        app.run(&script.call("stop project", &json!({}))?)?;
        harness.editor.timeline = Some(app.read_snapshot(false)?);
        harness.settle(size);
        println!("Project chords: {project_chords:?}");
        app.log.event(
            "track_chords_drawn",
            json!({"labels": chords, "project": project_chords, "idle": baseline}),
        )?;
        if chords.is_empty() {
            return Err("The project showed no chords during playback".into());
        }
        if drawn_text(&harness)
            .iter()
            .any(|text| chords.contains(*text))
        {
            return Err("Chord labels should clear on stop".into());
        }
        Ok(())
    })();
    app.log.event(
        "track_scales_project_checked",
        json!({"ok": result.is_ok(), "error": result.as_ref().err()}),
    )?;
    result.and(app.close())
}

#[test]
fn track_chords_follow_note_on_off_and_loop_wrap() -> Result<(), String> {
    let mut events = Vec::new();
    let mut add = |pitch: u32, channel: u32, on: u32, off: u32| {
        events.push((on, 0x2090007f | channel << 16 | pitch << 8));
        events.push((off, 0x20800000 | channel << 16 | pitch << 8));
    };
    // The F on another channel starts before the loop and is excluded.
    // One beat is 24,000 samples.
    add(65, 1, 0, 96_000);
    for pitch in [60, 64, 67, 69, 81] {
        add(pitch, 0, 24_000, 48_000);
    }
    for pitch in [60, 64, 67, 71] {
        add(pitch, 0, 48_000, 72_000);
    }
    add(66, 9, 24_000, 96_000);
    for pitch in [62, 64, 67] {
        add(pitch, 0, 72_000, 78_000);
    }
    for pitch in [60, 62, 65, 69] {
        add(pitch, 0, 78_000, 84_000);
    }
    for pitch in [60, 64] {
        add(pitch, 0, 84_000, 90_000);
    }
    for pitch in [60, 64, 67, 69, 71] {
        add(pitch, 0, 90_000, 96_000);
    }
    events.sort();
    let events: Vec<_> = events
        .into_iter()
        .map(|(sample, word)| json!({"sample":sample, "words":[word]}))
        .collect();
    let mut snapshot = json!({
        "sampleRate": 48000,
        "state": {"tempo":120, "isPlaying":true, "loopEnabled":true,
            "loopStartSamples":24000, "loopEndSamples":96000},
        "tracks": [
            {"trackIndex":0, "trackId":"chords", "clips":[
                {"clipId":1,"clipType":"midi","durationSamples":96000},
                {"clipId":3,"clipType":"midi","durationSamples":96000,"muted":true}
            ]},
            {"trackIndex":1, "trackId":"bass", "clips":[{"clipId":2,"clipType":"midi","durationSamples":96000}]},
            {"trackIndex":2, "trackId":"upper", "clips":[{"clipId":4,"clipType":"midi","durationSamples":96000}]}
        ],
        "view":{"tracks":[
            {"trackId":"chords","clips":[{"clipId":1,"events":events},{"clipId":3,"events":[
                {"sample":24000,"words":[0x20903d7fu32]}, {"sample":96000,"words":[0x20803d00u32]}
            ]}]},
            {"trackId":"bass","clips":[{"clipId":2,"events":[
                {"sample":24000,"words":[0x20902d7fu32]}, {"sample":60000,"words":[0x20802d00u32]},
                {"sample":72000,"words":[0x20902d7fu32]}, {"sample":90000,"words":[0x20802d00u32]}
            ]}]},
            {"trackId":"upper","clips":[{"clipId":4,"events":[
                {"sample":72000,"words":[0x2090477fu32]}, {"sample":78000,"words":[0x20804700u32]}
            ]}]}
        ]}
    });
    let enabled = [TRACK_SCALES.to_owned()];
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.layout = file::read("[root]\nview = 'builtin/track-scales'", &enabled)?;
    let size = egui::vec2(700.0, 400.0);
    snapshot["state"]["isPlaying"] = json!(false);
    harness.editor.timeline = Some(snapshot.clone().into());
    harness.settle(size);
    let project = harness
        .text(project_heading())
        .ok_or("Missing project scales")?;
    let baseline: BTreeSet<_> = drawn_text(&harness)
        .into_iter()
        .map(str::to_owned)
        .collect();
    snapshot["state"]["isPlaying"] = json!(true);
    for (sample, elapsed, expected_project, expected_track) in [
        (24_000, Duration::ZERO, Some("Im7"), Some("Im7")),
        (48_000, Duration::ZERO, Some("bIIIM7/I"), Some("bIIIM7")),
        (60_000, Duration::ZERO, Some("bIIIM7"), Some("bIIIM7")),
        (72_000, Duration::ZERO, Some("Vm7/I"), None),
        (78_000, Duration::ZERO, Some("IVm7/I"), Some("IVm7")),
        (84_000, Duration::ZERO, Some("Im"), None),
        (90_000, Duration::ZERO, None, None),
        (95_000, Duration::from_millis(35), Some("Im7"), Some("Im7")),
    ] {
        snapshot["state"]["playheadSamples"] = json!(sample);
        harness.editor.timeline = Some(snapshot.clone().into());
        harness.editor.timeline_at = Instant::now() - elapsed;
        harness.settle(size);
        let labels: BTreeSet<_> = drawn_text(&harness)
            .into_iter()
            .filter(|text| !baseline.contains(*text))
            .collect();
        let mut project_chords = Vec::new();
        let mut track_chords = Vec::new();
        for label in labels {
            for rect in harness.text_rects(label) {
                if project.y_range().contains(rect.center().y) {
                    project_chords.push(label);
                } else {
                    track_chords.push(label);
                }
            }
        }
        assert_eq!(
            project_chords,
            expected_project.into_iter().collect::<Vec<_>>(),
            "{sample}"
        );
        assert_eq!(
            track_chords,
            expected_track.into_iter().collect::<Vec<_>>(),
            "{sample}"
        );
    }
    snapshot["state"]["isPlaying"] = json!(false);
    harness.editor.timeline = Some(snapshot.into());
    harness.settle(size);
    assert_eq!(
        drawn_text(&harness).into_iter().collect::<BTreeSet<_>>(),
        baseline.iter().map(String::as_str).collect()
    );
    Ok(())
}
