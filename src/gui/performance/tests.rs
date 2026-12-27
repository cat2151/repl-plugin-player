//! Headless frames of the Execution pane with the observations the host gives.
use super::*;
use crate::gui::{
    dock::harness::{DEFAULT, Harness},
    settings::Settings,
};
use drawn::{bars, choose, shares};
use eframe::egui::{Color32, Event, Modifiers, MouseWheelSource, MouseWheelUnit, Rect, TouchPhase};
use meters::{AVG, MAX, RED};
use serde_json::json;

/// A block of 10 ms.
fn timing(stage: i32, track: i32, ms: f64) -> Value {
    json!({"stage": f64::from(stage), "track": track, "durationMs": ms,
        "frames": 480, "sampleRate": 48000, "block": 1})
}

fn timings(timings: &[Value]) -> Value {
    json!({"processingTimings": timings})
}

fn late(block: u64, completed: bool, tracks: &[(i32, f64, bool)]) -> Value {
    let tracks: Vec<_> = (tracks.iter())
        .map(|(track, ms, late)| json!({"track": track, "durationMs": ms, "late": late}))
        .collect();
    json!({"processingTimings": [timing(5, -1, 8.0)], "lateBatch": {"block": block,
        "frames": 480, "sampleRate": 48000, "completed": completed, "tracks": tracks}})
}

/// A meter that has just been observed, so that the next observation counts.
fn started(now: Instant) -> Performance {
    let mut meter = Performance::default();
    meter.record(&json!({}), now);
    meter
}

/// `count` tracks with a plugin, and an empty one after them.
fn harness(count: usize) -> Harness {
    let mut harness = Harness::new();
    harness.editor.settings.track_load = true;
    let tracks: Vec<_> = (0..=count)
        .map(|index| {
            let nodes = if index < count {
                json!([{"nodeId": "plugin"}])
            } else {
                json!([])
            };
            json!({"trackId": format!("t{index}"), "trackIndex": index, "nodes": nodes})
        })
        .collect();
    harness.editor.timeline = Some(json!({"tracks": tracks}).into());
    // The first frames load the DLLs and may outlast `WINDOW`, which drops the loads.
    harness.settle(DEFAULT);
    harness
}

fn draw(harness: &mut Harness, observations: &[Value]) {
    let now = Instant::now();
    harness.editor.performance = started(now);
    for observation in observations {
        harness.editor.performance.record(observation, now);
    }
    harness.settle(DEFAULT);
}

fn parts(harness: &Harness, name: &str) -> Vec<(Color32, Rect)> {
    drawn::parts(harness, name).unwrap()
}

fn pane(harness: &Harness) -> Rect {
    drawn::pane(harness).unwrap()
}

fn track(index: usize) -> String {
    crate::gui::clip_panes::track_label(index)
}

#[test]
fn performance_bar_overlays_the_average_and_the_maximum_of_each_track() {
    let mut harness = harness(2);
    draw(
        &mut harness,
        &[timings(&[
            timing(1, 0, 1.0),
            timing(1, 1, 3.0),
            timing(1, 0, 1.0),
            timing(1, 1, 6.0),
            timing(1, 2, 5.0),
            timing(5, -1, 9.0),
        ])],
    );
    assert_eq!(shares(&parts(&harness, &track(0))), [(AVG, 10)]);
    let heavy = parts(&harness, &track(1));
    assert_eq!(shares(&heavy), [(AVG, 45), (MAX, 15)]);
    assert_eq!(heavy[0].1.y_range(), heavy[1].1.y_range());
    assert_eq!(heavy[0].1.right(), heavy[1].1.left());
    // Neither the empty track nor the whole callback has a bar.
    assert_eq!(bars(&harness).len(), 3);
    assert!(drawn::row(&harness, &track(2)).unwrap().is_none());
}

#[test]
fn performance_bar_is_red_from_80_percent_of_the_buffer() {
    let mut harness = harness(2);
    draw(
        &mut harness,
        &[timings(&[timing(1, 0, 7.9), timing(1, 1, 8.0)])],
    );
    assert_eq!(shares(&parts(&harness, &track(0))), [(AVG, 79)]);
    assert_eq!(shares(&parts(&harness, &track(1))), [(AVG, 60), (RED, 20)]);

    // One heavy block among light ones.
    let mut blocks = vec![timing(1, 0, 1.0); 9];
    blocks.push(timing(1, 0, 11.0));
    let mut near = vec![timing(1, 1, 1.0); 9];
    near.push(timing(1, 1, 7.9));
    draw(&mut harness, &[timings(&blocks), timings(&near)]);
    assert_eq!(shares(&parts(&harness, &track(0))), [(AVG, 20), (RED, 80)]);
    assert_eq!(shares(&parts(&harness, &track(1))), [(AVG, 17), (MAX, 62)]);

    // Every block is over the buffer length.
    draw(
        &mut harness,
        &[timings(&[timing(1, 0, 13.0), timing(1, 0, 15.0)])],
    );
    assert_eq!(shares(&parts(&harness, &track(0))), [(AVG, 80), (RED, 20)]);
}

#[test]
fn performance_bar_is_red_for_the_track_that_made_a_block_late() {
    let mut harness = harness(2);
    for (completed, ms, red) in [(false, 7.0, 70), (true, 12.0, 100)] {
        draw(
            &mut harness,
            &[late(5, completed, &[(0, 2.0, false), (1, ms, true)])],
        );
        assert_eq!(shares(&parts(&harness, &track(0))), [(AVG, 20)]);
        let heavy = parts(&harness, &track(1));
        assert_eq!(shares(&heavy), [(AVG, red - 20), (RED, 20)]);
    }
    draw(&mut harness, &[late(5, false, &[(1, 0.0, true)])]);
    assert_eq!(parts(&harness, &track(1))[0].0, RED);
}

#[test]
fn performance_shows_the_master_last() {
    let mut harness = harness(1);
    draw(
        &mut harness,
        &[timings(&[timing(1, 0, 1.0), timing(3, -1, 9.0)])],
    );
    assert_eq!(shares(&parts(&harness, &track(0))), [(AVG, 10)]);
    assert_eq!(shares(&parts(&harness, "Master")), [(AVG, 70), (RED, 20)]);
}

#[test]
fn performance_scrolls_to_the_last_row() {
    let mut harness = harness(8);
    draw(&mut harness, &[]);
    let pane = pane(&harness);
    let visible = |harness: &Harness| {
        (harness.text_rects("Master").iter()).any(|rect| pane.contains_rect(*rect))
    };
    assert!(pane.height() < 100.0, "{pane:?}");
    assert!(!visible(&harness));
    harness.frame(DEFAULT, vec![Event::PointerMoved(pane.center())]);
    let wheel = Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: eframe::egui::vec2(0.0, -2000.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    };
    harness.frame(DEFAULT, vec![wheel]);
    for _ in 0..60 {
        harness.frame(DEFAULT, vec![]);
    }
    assert!(visible(&harness), "{:?}", harness.text_rects("Master"));
}

#[test]
fn performance_counts_a_late_block_once() {
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let mut meter = started(now);
    let running = late(7, false, &[(1, 7.0, true)]);
    meter.record(&running, at(100));
    let once = meter.totals(at(100));
    assert_eq!((once[&1].ms, once[&1].budget_ms), (7.0, 10.0));
    meter.record(&running, at(200));
    assert_eq!(meter.totals(at(200)), once);

    let done = late(7, true, &[(1, 12.0, true)]);
    meter.record(&done, at(300));
    let load = meter.totals(at(300))[&1];
    assert_eq!((load.avg(), load.max), (0.7, 1.2));
    meter.record(&done, at(400));
    meter.record(&done, at(799));
    assert!(meter.totals(at(799))[&1].is_dangerous());
    assert!(meter.totals(at(800)).is_empty());
}

#[test]
fn performance_ignores_what_is_older_than_a_pause() {
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let mut old = late(7, true, &[(1, 12.0, true)]);
    old["processingTimings"] = json!([timing(1, 0, 5.0)]);
    let mut meter = Performance::default();
    meter.record(&old, now);
    assert!(meter.totals(now).is_empty());
    meter.record(&old, at(100));
    assert_eq!(meter.totals(at(100)).keys().collect::<Vec<_>>(), [&0]);
    meter.record(&old, at(700));
    assert!(meter.totals(at(700)).is_empty());
    meter.record(&late(8, true, &[(1, 12.0, true)]), at(800));
    assert!(meter.totals(at(800))[&1].late);
}

#[test]
fn performance_bars_follow_the_settings_at_once_and_after_a_restart() {
    let directory = std::env::temp_dir().join(format!("rpp-track-load-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let status = directory.join("status.json");
    let settings = || Settings::new(Ok(status.clone()), Ok(directory.join("config.toml")));
    let mut harness = harness(2);
    harness.editor.settings = settings();
    // What `App::ui` does with two observations in a row.
    let observe = |harness: &mut Harness| {
        for _ in 0..2 {
            let observation = timings(&[timing(1, 0, 1.0), timing(1, 1, 6.0)]);
            harness.editor.record_load(&observation);
        }
        harness.settle(DEFAULT);
    };
    let has_row = |harness: &Harness| {
        ["Master", &track(0)]
            .iter()
            .any(|name| drawn::row(harness, name).unwrap().is_some())
    };

    observe(&mut harness);
    assert!(bars(&harness).is_empty() && !has_row(&harness));
    assert!(harness.editor.performance.batches.is_empty());

    std::fs::write(&status, r#"{"easy": false}"#).unwrap();
    choose(&mut harness, "settings_on").unwrap();
    observe(&mut harness);
    assert_eq!(shares(&parts(&harness, &track(0))), [(AVG, 10)]);
    assert_eq!(shares(&parts(&harness, &track(1))), [(AVG, 60)]);

    harness.editor.settings = settings();
    observe(&mut harness);
    assert_eq!(shares(&parts(&harness, &track(1))), [(AVG, 60)]);

    choose(&mut harness, "settings_off").unwrap();
    assert!(bars(&harness).is_empty() && !has_row(&harness));
    assert!(!settings().track_load);
    let saved = crate::status::read(&status).unwrap();
    assert_eq!(saved["easy"], false, "another key was lost");
    std::fs::remove_dir_all(&directory).unwrap();
}
