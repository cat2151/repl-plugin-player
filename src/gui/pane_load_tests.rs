//! Loading a project, as after a restart: the panes take the inputs at their saved places,
//! although the loaded tracks and plugins reuse the IDs the tracks before the load had.
use super::*;
use serde_json::{json, Value};

/// A track as the timeline read gives it: the instrument `plugin:0` takes the track's MIDI
/// and, through an effect `effect:0` when there is one, feeds the track output.
fn track(id: &str, instrument: Option<(i64, &str)>, effect: Option<(i64, &str)>) -> Value {
    let plugin = |node: &str, (instance, name): (i64, &str)| json!({"nodeId": node, "displayName": name, "isPlugin": true, "instanceId": instance});
    let end = |kind: &str, node: &str, instance: i64| json!({"type": kind, "nodeId": node, "instanceId": instance, "busIndex": 0});
    let link = |bus: &str, source: Value, target: Value| json!({"busType": bus, "source": source, "target": target});
    let mut nodes =
        vec![json!({"nodeId": "builtin:track_gain", "isPlugin": false, "instanceId": -1})];
    let mut connections = vec![];
    if let Some(instrument) = instrument {
        nodes.push(plugin("plugin:0", instrument));
        let source = end("plugin", "plugin:0", instrument.0);
        let input = end("graphInput", "graph:input", -1);
        connections.push(link("event", input, source.clone()));
        let output = match effect {
            Some(effect) => {
                nodes.push(plugin("effect:0", effect));
                let target = end("plugin", "effect:0", effect.0);
                connections.push(link("audio", source, target.clone()));
                target
            }
            None => source,
        };
        let track_output = end("graphOutput", "graph:output", -1);
        connections.push(link("audio", output, track_output));
    }
    json!({"trackId": id, "nodes": nodes, "graph": {"connections": connections}})
}

#[test]
fn a_loaded_project_takes_each_pane_input_from_its_saved_place() {
    let directory = std::env::temp_dir().join(format!("rpp-pane-load-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let status = directory.join("status.json");
    let scope = |instance: &str, track: usize, node: &str| {
        json!({"view": "builtin/scope", "instance": instance, "track": track,
            "node": node, "output": true, "bus": 0})
    };
    let saved = json!({"easy": false, "pane_inputs": [
        scope("startup", 0, "Surge XT"),
        scope("melody", 2, "sforzando"),
        {"view": "builtin/note-flow", "instance": "melody", "track": 2},
    ]});
    std::fs::write(&status, saved.to_string()).unwrap();
    let settings = settings::Settings::new(Ok(status.clone()), Ok(directory.join("config.toml")));
    let layout = dock::initial(settings.extensions());
    let mut editor = Editor::new(vec![], settings, None, layout);
    editor.open_pane_inputs(Some(status));

    // After the startup instrument: the engine's tracks before any project is loaded.
    // The UAPMD JS runtime gives the count before any load as 0.0.
    editor.timeline = Some(json!({"projectLoads": 0.0, "tracks": [
        track("track_1", Some((0, "Surge XT")), None),
        track("track_2", None, None),
        track("track_3", None, None),
    ]}));
    editor.follow_timeline();
    // The loaded project: `track_1`..`track_3` and `plugin:0` are now other instruments.
    editor.timeline = Some(json!({"projectLoads": 1, "tracks": [
        track("track_0", Some((1, "Vaporizer2")), None),
        track("track_1", Some((2, "Dexed")), None),
        track("track_2", Some((3, "sforzando")), Some((4, "TONE3000"))),
        track("track_3", Some((5, "Surge XT")), Some((6, "Surge XT Effects"))),
    ]}));
    editor.follow_timeline();

    let label = |view: &str, instance: &str| {
        editor.pane_label(&(view.to_owned(), Some(instance.to_owned())))
    };
    let track_2 = editor.scope_panes.track_label("track_2").map(str::to_owned);
    assert_eq!(label("builtin/note-flow", "melody"), track_2);
    let melody = label("builtin/scope", "melody").unwrap_or_default();
    assert!(
        melody.starts_with(track_2.as_deref().unwrap()) && melody.contains("sforzando"),
        "{melody}"
    );
    // Nothing in the project is at the startup instrument's place.
    assert_eq!(label("builtin/scope", "startup"), None);
    std::fs::remove_dir_all(&directory).unwrap();
}
