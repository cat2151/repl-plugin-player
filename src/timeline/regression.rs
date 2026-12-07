//! What the piano rolls show for tracks, clips and a loop; the cells are
//! `tests/e2e/timeline-view.js`.
use crate::{control::Control, e2e_script::Script};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Runs the mutation cell `title` and waits for its job.
fn mutate(app: &mut Control, script: &Script, title: &str) -> Result<(), String> {
    app.run(script.cell(title)?)?;
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        app.poll()?;
        let job: Value =
            serde_json::from_str(&app.eval(script.cell("job")?, "timeline view mutation")?)
                .map_err(|e| e.to_string())?;
        match job["state"].as_str() {
            Some("completed") => return Ok(()),
            Some("failed") => return Err(format!("Timeline view mutation failed: {job}")),
            _ if Instant::now() >= until => return Err("Timeline view mutation timed out".into()),
            _ => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

pub fn run(app: &mut Control, script: &Script) -> Result<(), String> {
    app.run(script.cell("load a named patch")?)?;
    let initial = app.read_timeline_with_signal_graph(true)?;
    let view = timeline_view::projection::project(&initial);
    if view.tracks.len() != 3
        || view.tracks[0].plugins.is_empty()
        || !view.tracks[1..]
            .iter()
            .all(timeline_view::projection::Track::is_empty)
    {
        return Err("Expected one instrument track and two empty startup tracks".into());
    }
    check_signal_graph(&initial, &view)?;
    let nodes = initial["signalGraph"]["tracks"][0]["nodes"]
        .as_array()
        .ok_or("Signal Flow omitted plugin nodes")?;
    if !nodes.iter().any(|node| {
        node["name"] == "Surge XT" && node["patch_name"] == "patches_factory/Basses/Attacky.fxp"
    }) {
        return Err(format!(
            "Signal Flow omitted the loaded patch name: {nodes:?}"
        ));
    }
    let device = &initial["signalGraph"]["device"];
    if device["name"].as_str().is_none_or(str::is_empty)
        || device["channels"].as_u64().unwrap_or(0) == 0
    {
        return Err(format!(
            "Signal Flow omitted the opened audio device: {device}"
        ));
    }
    check_signal_graph_mix(app, script, &initial)?;
    let mut activity: repl_extension_api::signal_graph::Graph =
        serde_json::from_value(initial["signalGraph"].clone())
            .map_err(|error| error.to_string())?;
    app.graph_scopes().ok_or("Graph observer missing")?.sync(
        Default::default(),
        Default::default(),
        Some(&activity),
    )?;
    check_note_pulse(app, script, &mut activity)?;
    mutate(app, script, "add a track")?;
    let added = app.read_timeline()?;
    let view = timeline_view::projection::project(&added);
    let added_track = view.tracks.get(3).filter(|track| track.is_empty());
    let added_id = added_track
        .ok_or("Explicit empty track was hidden")?
        .id
        .clone();
    mutate(app, script, "remove track 1")?;
    let moved = app.read_timeline_with_signal_graph(true)?;
    let view = timeline_view::projection::project(&moved);
    if view.tracks.len() != 3 || view.tracks[2].id != added_id || view.tracks[2].index != 2 {
        return Err("Explicit empty track lost its identity after reindexing".into());
    }
    check_signal_graph(&moved, &view)?;
    app.run(script.cell("chord at beat one")?)?;
    let clips = app.read_timeline_with_signal_graph(true)?;
    let view = timeline_view::projection::project(&clips);
    let clip = &view.tracks[0].clips[0];
    if (clip.start - 1.0).abs() > 0.001
        || clip.notes.len() != 2
        || clip
            .notes
            .iter()
            .any(|n| (n.start - 1.0).abs() > 0.001 || (n.end - 3.0).abs() > 0.001)
    {
        return Err("Native clip timing did not produce an aligned chord at beat one".into());
    }
    let graph_clips = &clips["signalGraph"]["tracks"][0]["clips"];
    if graph_clips[0]["kind"] != "midi" || graph_clips[0]["name"].as_str().is_none_or(str::is_empty)
    {
        return Err(format!(
            "Signal Flow omitted the MIDI input clip: {graph_clips}"
        ));
    }
    app.run(script.cell("loop on track 0")?)?;
    let until = Instant::now() + Duration::from_millis(1100);
    let mut observed = 0;
    let mut saw_clip_pulse = false;
    while Instant::now() < until {
        app.poll()?;
        let data = app.read_timeline()?;
        let view = timeline_view::projection::project(&data);
        if view.tracks[0].clips.len() != 2
            || view.tracks[0].clips[1].notes.len() != 4
            || view.loop_end.is_none_or(|end| (end - 4.0).abs() > 0.001)
        {
            return Err(
                "Playing loop visualization omitted notes or changed ordinary clips".into(),
            );
        }
        observed += 1;
        let scopes = app.graph_scopes().ok_or("Graph observer missing")?;
        scopes.read_activity(&mut activity);
        saw_clip_pulse |= !activity.tracks[0].activity.events.is_empty();
        app.log.event("timeline_view", json!({"snapshot":data}))?;
        std::thread::sleep(Duration::from_millis(25));
    }
    if !saw_clip_pulse {
        return Err("Signal Flow missed Note On from MIDI clip playback".into());
    }
    if std::env::var_os("REPL_SIGNAL_ACTIVITY_TIMING").is_some() {
        compare_signal_activity_timing(app, &mut activity)?;
    }
    app.graph_scopes().ok_or("Graph observer missing")?.sync(
        Default::default(),
        Default::default(),
        None,
    )?;
    if observed < 10 {
        return Err("Loop display could not acquire a stable playback snapshot".into());
    }
    app.stop("timeline view regression complete")?;
    let until = Instant::now() + Duration::from_secs(10);
    while app.stopping {
        app.poll()?;
        if Instant::now() >= until {
            return Err("Timeline view Stop timed out".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let stopped_data = app.read_timeline()?;
    app.log
        .event("timeline_view_stopped", json!({"snapshot":stopped_data}))?;
    let stopped = timeline_view::projection::project(&stopped_data);
    if stopped.tracks[0].clips.len() != 2 || stopped.playing {
        return Err("Stopped loop disappeared from the display".into());
    }
    app.run(script.cell("save and reload loop")?)?;
    let reloaded = app.read_timeline_with_signal_graph(true)?;
    let restored = timeline_view::projection::project(&reloaded);
    if !reloaded["signalGraph"]["tracks"][0]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|node| {
            node["name"] == "Surge XT" && node["patch_name"] == "patches_factory/Basses/Attacky.fxp"
        })
    {
        return Err("Project restoration omitted the selected Signal Flow patch name".into());
    }
    if restored.tracks[0].clips.len() != 2
        || restored.tracks[0].clips[1].notes.len() != 4
        || restored.loop_end.is_some()
    {
        return Err("Project restoration omitted the loop from the timeline".into());
    }
    app.run(script.cell("play restored loop")?)?;
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let data = app.read_timeline()?;
        let view = timeline_view::projection::project(&data);
        if view.playing
            && view.tracks[0].clips.len() == 2
            && view.tracks[0].clips[1].notes.len() == 4
        {
            break;
        }
        if Instant::now() >= until {
            return Err("Restored loop did not enter playback".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    app.run(script.cell("stop restored loop")?)?;
    app.run(script.cell("clear the loop")?)?;
    if timeline_view::projection::project(&app.read_timeline()?).tracks[0]
        .clips
        .len()
        != 2
    {
        return Err("Disabling transport loop removed ordinary clips".into());
    }
    app.run(script.cell("loop on track 1")?)?;
    if timeline_view::projection::project(&app.read_timeline()?).tracks[1].is_empty() {
        return Err("The loop track still appeared empty".into());
    }
    app.run(script.cell("clear the loop")?)?;
    if timeline_view::projection::project(&app.read_timeline()?)
        .tracks
        .len()
        != 3
    {
        return Err("A track vanished when looping was disabled".into());
    }
    app.run(script.cell("live sequence projection")?)?;
    let view = timeline_view::projection::project(&app.read_timeline()?);
    let clip = view.tracks[0].clips.last().ok_or("Missing live sequence")?;
    if clip.notes.iter().map(|n| n.pitch).collect::<Vec<_>>() != [60, 64, 62, 65] {
        return Err("Live JavaScript sequence numbers did not reach the timeline".into());
    }
    app.run(script.cell("update live sequence projection")?)?;
    let view = timeline_view::projection::project(&app.read_timeline()?);
    let clip = view.tracks[0]
        .clips
        .last()
        .ok_or("Missing updated sequence")?;
    if clip.notes.iter().map(|n| n.pitch).collect::<Vec<_>>() != [67, 71, 69, 72] {
        return Err("Live sequence update did not reach the timeline".into());
    }
    app.run(script.cell("clear live sequence projection")?)?;
    Ok(())
}

fn compare_signal_activity_timing(
    app: &mut Control,
    graph: &mut repl_extension_api::signal_graph::Graph,
) -> Result<(), String> {
    // Alternate whole loop periods to compare the same repeating material with
    // and without capture. Log the timings without an environment-specific threshold.
    for enabled in [false, true, false, true] {
        app.graph_scopes().ok_or("Graph observer missing")?.sync(
            Default::default(),
            Default::default(),
            enabled.then_some(&*graph),
        )?;
        app.observe("Signal Flow timing reset")?;
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
            app.poll()?;
            if enabled {
                app.graph_scopes()
                    .ok_or("Graph observer missing")?
                    .read_activity(graph);
            }
            app.observe(if enabled {
                "Signal Flow on"
            } else {
                "Signal Flow off"
            })?;
        }
    }
    Ok(())
}

fn check_signal_graph_mix(
    app: &mut Control,
    script: &Script,
    initial: &Value,
) -> Result<(), String> {
    let graph = &initial["signalGraph"];
    let track_id = graph["tracks"][1]["id"]
        .as_str()
        .ok_or("Signal Flow omitted the mute target track ID")?;
    let project_loads = graph["project_loads"]
        .as_u64()
        .ok_or("Signal Flow omitted the project load count")?;
    app.run(script.cell("set mute test gain")?)?;
    for (field, loads, expected_muted, expected_solo) in [
        ("muted", project_loads + 1, false, false),
        ("solo", project_loads + 1, false, false),
        ("muted", project_loads, true, false),
        ("solo", project_loads, true, true),
        ("muted", project_loads, false, true),
        ("solo", project_loads, false, false),
    ] {
        app.toggle_signal_graph_mix(track_id, loads, field)?;
        let snapshot = app.read_timeline_with_signal_graph(true)?;
        let tracks = &snapshot["signalGraph"]["tracks"];
        let mix: Value = serde_json::from_str(&app.eval(
            script.cell("read mute test mix")?,
            "Signal Flow mix regression",
        )?)
        .map_err(|error| error.to_string())?;
        if tracks[0]["muted"] != false
            || tracks[1]["muted"] != expected_muted
            || tracks[2]["muted"] != false
            || tracks[0]["solo"] != false
            || tracks[1]["solo"] != expected_solo
            || tracks[2]["solo"] != false
            || mix["muted"] != expected_muted
            || mix["solo"] != expected_solo
            || mix["gain"] != 0.375
        {
            return Err(format!(
                "Signal Flow {field} produced an unexpected mix: {mix}"
            ));
        }
    }
    Ok(())
}

fn check_note_pulse(
    app: &mut Control,
    script: &Script,
    graph: &mut repl_extension_api::signal_graph::Graph,
) -> Result<(), String> {
    for title in [
        "audition note on",
        "audition note off",
        "audition note on",
        "audition note off",
    ] {
        // Let the previous event expire so this check also covers Note Off.
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            app.graph_scopes()
                .ok_or("Graph observer missing")?
                .read_activity(graph);
            if graph.tracks[0].activity.events.is_empty() {
                break;
            }
            if Instant::now() >= deadline {
                return Err("Signal Flow UMP activity did not expire".into());
            }
            app.poll()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        app.run(script.cell(title)?)?;
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut saw_event = false;
        let mut saw_audio = false;
        loop {
            app.graph_scopes()
                .ok_or("Graph observer missing")?
                .read_activity(graph);
            saw_event |= !graph.tracks[0].activity.events.is_empty();
            saw_audio |= graph.tracks[0].activity.audio.keys().any(|port| {
                matches!(
                    port.node,
                    repl_extension_api::signal_graph::Endpoint::Node { .. }
                )
            }) && graph.master.as_ref().is_some_and(|master| {
                master
                    .activity
                    .audio
                    .keys()
                    .any(|port| port.node == repl_extension_api::signal_graph::Endpoint::Output)
            });
            if saw_event && (saw_audio || title.ends_with("off")) {
                break;
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "Signal Flow did not observe {title} (event: {saw_event}, audio to Master: {saw_audio})"
                ));
            }
            app.poll()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        if graph.tracks[1..]
            .iter()
            .any(|track| !track.activity.events.is_empty() || !track.activity.audio.is_empty())
        {
            return Err("Signal Flow lit another track during audition".into());
        }
    }
    Ok(())
}

fn check_signal_graph(
    snapshot: &Value,
    view: &timeline_view::projection::View,
) -> Result<(), String> {
    let graph: repl_extension_api::signal_graph::Graph =
        serde_json::from_value(snapshot["signalGraph"].clone())
            .map_err(|error| error.to_string())?;
    let same_tracks = graph.tracks.len() == view.tracks.len()
        && graph
            .tracks
            .iter()
            .zip(&view.tracks)
            .all(|(track, expected)| {
                track.id == expected.id
                    && track.index == expected.index
                    && graph.routes.iter().any(|route| {
                        route.track == track.index && route.source == 0 && route.master
                    })
            });
    let ordered_nodes = &graph.tracks[0];
    let has_nodes = ordered_nodes
        .edges
        .as_ref()
        .is_some_and(|edges| !edges.is_empty())
        || ordered_nodes
            .linear
            .as_ref()
            .is_some_and(|order| order.len() > 1);
    if !same_tracks || !has_nodes || graph.master.is_none_or(|master| master.outputs == 0) {
        return Err(format!(
            "Signal graph omitted track, node or Master routing data: {}",
            snapshot["signalGraph"]
        ));
    }
    Ok(())
}
