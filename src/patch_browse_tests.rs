use super::*;
use crate::{
    patch_browser::tests::{last_launched, record, selected},
    resident_ipc::{Open, ToEditor, ToPlayer},
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// Selections share one state file per process, so the tests that receive them take turns.
static STATE_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn state_file_turn() -> std::sync::MutexGuard<'static, ()> {
    STATE_FILE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn start() -> Result<Link, String> {
    Link::start(Path::new("player.exe"), record)
}

fn call(api: &str, input: Value) -> Value {
    dispatch(api, &input).unwrap()
}

fn next_events() -> Vec<Value> {
    let start = Instant::now();
    loop {
        assert!(start.elapsed() < Duration::from_secs(60), "timed out");
        let Value::Array(events) = call("patchBrowser.poll", json!({})) else {
            panic!("poll returns an array");
        };
        if !events.is_empty() {
            return events;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A player offering each patch with its state, then hiding the browser;
/// returns every message the app sent it.
fn player(name: String, patches: &'static [(&'static str, &'static [u8])]) -> Vec<ToPlayer> {
    let (mut out, mut input) = resident_ipc::connect(&name).unwrap();
    let mut received = vec![input.receive::<ToPlayer>().unwrap().unwrap()];
    for (patch, bytes) in patches {
        let shared = out.share(bytes).unwrap();
        let mut offer = selected(patch);
        offer.state = shared.reference.clone();
        out.send(&ToEditor::Selected(offer)).unwrap();
        received.push(input.receive::<ToPlayer>().unwrap().unwrap());
        drop(shared);
    }
    out.send(&ToEditor::BrowserClosed {
        target: Open::Patch { track: 0 },
    })
    .unwrap();
    received.push(input.receive::<ToPlayer>().unwrap().unwrap());
    out.send(&ToEditor::BrowserClosed {
        target: Open::Patch { track: 0 },
    })
    .unwrap();
    received
}

#[test]
fn selections_bring_their_state_and_the_last_accepted_one_becomes_one_cell() {
    let _turn = state_file_turn();
    start_with(start);
    call("patchBrowser.open", json!({"track":2}));
    const PATCHES: &[(&str, &[u8])] =
        &[("a/Attacky.fxp", b"first state"), ("b/Bad.fxp", b"second")];
    let name = last_launched();
    let player = std::thread::spawn(move || player(name, PATCHES));

    for (index, (patch, bytes)) in PATCHES.iter().enumerate() {
        let events = next_events();
        let [event] = events.as_slice() else {
            panic!("{events:?}");
        };
        assert_eq!(event["kind"], "selected");
        assert_eq!(event["format"], "CLAP");
        assert_eq!(event["pluginId"], "org.surge-synth-team.surge-xt");
        assert_eq!(event["patch"], *patch);
        let file = event["stateFile"].as_str().unwrap();
        assert_eq!(std::fs::read(file).unwrap(), *bytes);
        // The second one fails in the script and must not become the cell.
        let error = if index == 0 {
            json!(null)
        } else {
            json!("failed")
        };
        call("patchBrowser.answer", json!({ "error": error }));
    }
    assert_eq!(next_events(), vec![json!({"kind":"closed","error":null})]);
    let cell = take_cell().expect("one cell");
    assert_eq!(
        cell.code,
        "{\n    const track = 2;\n    include('builtin/lib/patch.js').use({format:'CLAP', plugin:'Surge XT', patch:'a/Attacky.fxp', track});\n}"
    );
    assert!(take_cell().is_none());

    // Browsing again asks the same player; nothing chosen, no cell.
    call("patchBrowser.open", json!({"track":0}));
    // The stand-in ends right after hiding, which may close the link in the same poll.
    assert_eq!(next_events()[0], json!({"kind":"closed","error":null}));
    assert!(take_cell().is_none());
    let open = ToPlayer::Open(Open::Patch { track: 0 });
    assert_eq!(
        player.join().unwrap(),
        vec![
            open.clone(),
            ToPlayer::Applied(Ok(())),
            ToPlayer::Applied(Err("failed".into())),
            open
        ]
    );
}

#[test]
fn opening_needs_the_browsed_track() {
    assert_eq!(
        dispatch("patchBrowser.open", &json!({})),
        Err(t("patch_browse_02").to_owned())
    );
}

#[test]
fn polling_without_a_browser_reports_it_closed_with_an_error() {
    assert_eq!(
        call("patchBrowser.poll", json!({})),
        json!([{"kind":"closed","error":t("patch_browse_01")}])
    );
    assert!(dispatch("patchBrowser.answer", &json!({"error":null})).is_err());
}

#[test]
fn signal_flow_kit_keeps_browsing_the_replaced_node_until_close() {
    start_with(start);
    let request = NodeBrowser {
        request: 7,
        master: false,
        plugin: selected("kit").plugin,
        event_input: true,
        drum_track: Some(2),
        preset: None,
    };
    open_node(42, 1, request.clone()).unwrap();
    let name = last_launched();
    let target = request.kit_target().unwrap();
    let reopen = NodeBrowser {
        request: 8,
        preset: Some(crate::resident_ipc::NodePreset {
            label: "Current kit".into(),
            path: Some("X:/kits/current.sfz".into()),
            value: None,
        }),
        ..request.clone()
    };
    let expected = reopen.clone();
    let player = std::thread::spawn(move || {
        let (mut out, mut input) = resident_ipc::connect(&name).unwrap();
        assert_eq!(
            input.receive::<ToPlayer>().unwrap(),
            Some(ToPlayer::OpenNode(request))
        );
        for patch in ["First kit", "Second kit"] {
            let state = out.share(patch.as_bytes()).unwrap();
            let mut offer = selected(patch);
            offer.target = target;
            offer.state = state.reference.clone();
            out.send(&ToEditor::Selected(offer)).unwrap();
            assert_eq!(
                input.receive::<ToPlayer>().unwrap(),
                Some(ToPlayer::Applied(Ok(())))
            );
        }
        out.send(&ToEditor::BrowserClosed { target }).unwrap();
        assert_eq!(
            input.receive::<ToPlayer>().unwrap(),
            Some(ToPlayer::OpenNode(expected))
        );
    });
    let until = Instant::now() + Duration::from_secs(5);
    let next = || loop {
        if let Some(event) = poll_node() {
            break event;
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(1));
    };
    for (instance, patch) in [(42, "First kit"), (43, "Second kit")] {
        let (location, node, events) = next();
        assert_eq!(location, (instance, 1));
        assert!(node.matches_target(target));
        let [Event::Selected(offer)] = events.as_slice() else {
            panic!("expected a kit selection");
        };
        assert_eq!(offer.preset_name.as_deref(), Some(patch));
        assert_eq!(
            resident_ipc::read_state(&offer.state).unwrap(),
            patch.as_bytes()
        );
        move_node(node.request, instance + 1, &offer.plugin);
        answer_node(Ok(())).unwrap();
    }
    let (_, _, events) = next();
    assert!(matches!(&events[..], [Event::Hidden(open)] if *open == target));
    assert!(BROWSER.with_borrow(|browser| browser.node_instance.is_none()));
    open_node(42, 1, reopen).unwrap();
    player.join().unwrap();
}

/// A player that answers `open` with each of `offers` and then sends `closing`;
/// returns every message the app sent it.
fn offering_player(name: String, offers: Vec<Selected>, closing: ToEditor) -> Vec<ToPlayer> {
    let (mut out, mut input) = resident_ipc::connect(&name).unwrap();
    let mut received = vec![input.receive::<ToPlayer>().unwrap().unwrap()];
    for mut offer in offers {
        let shared = out.share(b"kit state").unwrap();
        offer.state = shared.reference.clone();
        out.send(&ToEditor::Selected(offer)).unwrap();
        received.push(input.receive::<ToPlayer>().unwrap().unwrap());
        drop(shared);
    }
    out.send(&closing).unwrap();
    received
}

#[test]
fn the_kit_browser_offers_kits_for_the_browsed_track_and_a_confirmed_close_ends_it() {
    let _turn = state_file_turn();
    start_with(start);
    call("patchBrowser.open", json!({"track":2, "kind":"kit"}));
    let kit = Kind::Kit.open();
    let mut chosen = selected("Kits/Breakbeat.sfz");
    chosen.target = kit;
    // A selection for another browser, left from before, is refused without reaching the script.
    let stale = selected("a/Attacky.fxp");
    let name = last_launched();
    let player = std::thread::spawn(move || {
        offering_player(
            name,
            vec![stale, chosen],
            ToEditor::BrowserConfirmed { target: kit },
        )
    });

    let events = next_events();
    let [event] = events.as_slice() else {
        panic!("{events:?}");
    };
    let file = event["stateFile"].as_str().unwrap().to_owned();
    assert_eq!(
        *event,
        json!({"kind":"selected","format":"CLAP","pluginId":"org.surge-synth-team.surge-xt",
            "plugin":"Surge XT","patch":"Kits/Breakbeat.sfz","stateFile":file})
    );
    assert_eq!(std::fs::read(&file).unwrap(), b"kit state");
    call("patchBrowser.answer", json!({"error":null}));
    // The stand-in ends right after closing, which may close the link in the same poll.
    assert_eq!(next_events()[0], json!({"kind":"closed","error":null}));
    let cell = take_cell().expect("one cell");
    assert_eq!(
        cell.code,
        "{\n    const track = 2;\n    include('builtin/lib/patch.js').use({format:'CLAP', plugin:'Surge XT', patch:'Kits/Breakbeat.sfz', track});\n}"
    );
    assert_eq!(
        player.join().unwrap(),
        vec![
            ToPlayer::Open(Open::Kit {
                track: 0,
                layer: None,
                song: 0,
                request: 0
            }),
            ToPlayer::Applied(Err(t("patch_browse_01").into())),
            ToPlayer::Applied(Ok(())),
        ]
    );
}

#[test]
fn closing_the_kit_browser_without_a_kit_ends_the_browse_without_a_cell() {
    start_with(start);
    call(
        "patchBrowser.open",
        json!({"track":0, "kind":"kit", "cell":false}),
    );
    let target = Kind::Kit.open();
    let name = last_launched();
    let player =
        std::thread::spawn(move || offering_player(name, vec![], ToEditor::KitClosed { target }));
    assert_eq!(next_events()[0], json!({"kind":"closed","error":null}));
    assert!(take_cell().is_none());
    assert_eq!(player.join().unwrap(), vec![ToPlayer::Open(target)]);
}

#[test]
fn effect_selections_without_a_cell_bring_their_state() {
    let _turn = state_file_turn();
    start_with(start);
    call(
        "patchBrowser.open",
        json!({"track":1, "kind":"effect", "cell":false}),
    );
    let target = Kind::Effect.open();
    let mut chosen = selected("Hall");
    chosen.target = target;
    let name = last_launched();
    let player = std::thread::spawn(move || {
        offering_player(name, vec![chosen], ToEditor::BrowserClosed { target })
    });
    let events = next_events();
    let [event] = events.as_slice() else {
        panic!("{events:?}");
    };
    let file = event["stateFile"].as_str().unwrap().to_owned();
    assert_eq!(
        *event,
        json!({"kind":"selected","format":"CLAP","pluginId":"org.surge-synth-team.surge-xt",
            "plugin":"Surge XT","patch":"Hall","stateFile":file})
    );
    call("patchBrowser.answer", json!({"error":null}));
    // The stand-in ends right after closing, which may close the link in the same poll.
    assert_eq!(next_events()[0], json!({"kind":"closed","error":null}));
    assert!(take_cell().is_none());
    assert_eq!(
        player.join().unwrap(),
        vec![ToPlayer::Open(target), ToPlayer::Applied(Ok(()))]
    );
}

#[test]
fn a_browser_asked_for_again_on_a_sound_takes_only_what_is_picked_from_then_on() {
    let _turn = state_file_turn();
    start_with(start);
    let open = |preset: &str| {
        call(
            "patchBrowser.open",
            json!({"track":1, "kind":"kit", "cell":false, "current":{"format":"CLAP",
                "pluginId":"org.surge-synth-team.surge-xt", "plugin":"Surge XT", "preset":preset}}),
        )
    };
    open("Kits/First.sfz");
    let name = last_launched();
    let (first_asked, asked) = std::sync::mpsc::channel();
    let player = std::thread::spawn(move || {
        let (mut out, mut input) = resident_ipc::connect(&name).unwrap();
        let mut node = || match input.receive::<ToPlayer>().unwrap() {
            Some(ToPlayer::OpenNode(node)) => node,
            other => panic!("{other:?}"),
        };
        let first = node();
        first_asked.send(()).unwrap();
        let second = node();
        let targets = [&first, &second].map(|node| node.kit_target().unwrap());
        // The player closes the browser shown before it shows the one asked for.
        out.send(&ToEditor::BrowserClosed { target: targets[0] })
            .unwrap();
        let mut answers = Vec::new();
        for (target, patch) in targets
            .into_iter()
            .zip(["Kits/Late.sfz", "Kits/Picked.sfz"])
        {
            let shared = out.share(b"kit state").unwrap();
            let mut offer = selected(patch);
            (offer.target, offer.state) = (target, shared.reference.clone());
            out.send(&ToEditor::Selected(offer)).unwrap();
            answers.push(input.receive::<ToPlayer>().unwrap().unwrap());
        }
        out.send(&ToEditor::BrowserClosed { target: targets[1] })
            .unwrap();
        ([first, second].map(|node| node.preset.unwrap()), answers)
    });
    while asked.try_recv().is_err() {
        assert_eq!(call("patchBrowser.poll", json!({})), json!([]));
        std::thread::sleep(Duration::from_millis(2));
    }
    open("Kits/Second.sfz");
    let events = next_events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["patch"], "Kits/Picked.sfz");
    call("patchBrowser.answer", json!({"error":null}));
    assert_eq!(next_events()[0], json!({"kind":"closed","error":null}));
    let (presets, answers) = player.join().unwrap();
    assert_eq!(
        presets.map(|preset| preset.path.unwrap()),
        ["Kits/First.sfz", "Kits/Second.sfz"]
    );
    assert_eq!(
        answers,
        [
            ToPlayer::Applied(Err(t("patch_browse_01").into())),
            ToPlayer::Applied(Ok(()))
        ]
    );
}

#[test]
fn an_effect_browser_opens_on_the_preset_file_and_its_selector() {
    let current = json!({"format":"CLAP", "pluginId":"id.Effects", "plugin":"Effects",
        "preset":"Reverb/Room.fx", "value":"Room"});
    let node = opening_on(Kind::Effect, &current).unwrap().unwrap();
    assert!(!node.event_input && node.kit_target().is_none());
    assert_eq!(
        (&*node.plugin.format, &*node.plugin.id),
        ("CLAP", "id.Effects")
    );
    let preset = node.preset.unwrap();
    assert_eq!(preset.path.as_deref(), Some("Reverb/Room.fx"));
    assert_eq!(preset.value.as_deref(), Some("Room"));
    assert!(opening_on(Kind::Effect, &Value::Null).unwrap().is_none());
    assert!(opening_on(Kind::Effect, &json!({"format":"CLAP"})).is_err());
}
