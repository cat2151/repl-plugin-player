//! A `builtin/step-sequencer` pane in the dock without an engine: the keys of
//! `keybinds.toml` while it has focus, `F6` into it, and what `openExtension` and the GUI's
//! track choice send to `repl.stepSequencer`. The S numbers are the rows of its spec.
use crate::gui::clip_panes::step_sequencer_focus;
use crate::gui::dock::{
    file,
    harness::{DEFAULT, Harness},
};
use eframe::egui::{self, Event, Key, Modifiers, PointerButton};
use repl_extension_api::step_sequencer::Gesture;

const NAME: &str = crate::extension::STEP_SEQUENCER;
const LAYOUT: &str = r#"
[root]
row = [
  { width = 1, tabs = [
    { view = "editor", active = true },
    { view = "main" },
  ] },
  { width = 2, view = "builtin/step-sequencer", instance = "steps" },
]
"#;

fn key() -> (String, Option<String>) {
    (NAME.to_owned(), Some("steps".to_owned()))
}

fn harness() -> Harness {
    let enabled = [NAME.to_owned()];
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.layout = file::read(LAYOUT, &enabled).unwrap();
    harness.settle(DEFAULT);
    harness
}

/// The calls sent for the pane since the last look.
fn sent(harness: &mut Harness) -> Vec<String> {
    let pane = harness.editor.clip_panes.steps.get_mut(&key());
    pane.map(|pane| std::mem::take(&mut pane.sent))
        .unwrap_or_default()
}

fn action(name: &str) -> String {
    format!("repl.stepSequencer.do(\"steps\", \"{name}\")")
}

fn focused(harness: &Harness) -> bool {
    let focus = step_sequencer_focus(&key());
    harness.ctx.memory(|memory| memory.has_focus(focus))
}

/// Presses `text` and releases it; `held` presses it again before the release, which egui
/// marks as a repeat because the key is still down.
fn press(harness: &mut Harness, text: &str, held: bool) {
    let event = |pressed| crate::keybinds::key_event(text, pressed).unwrap();
    harness.frame(DEFAULT, vec![event(true)]);
    if held {
        harness.frame(DEFAULT, vec![event(true)]);
    }
    harness.frame(DEFAULT, vec![event(false)]);
}

/// Focus by a click on the pane's toolbar, as a user gives it.
fn click_pane(harness: &mut Harness) {
    let at = harness
        .text("meas. 1")
        .expect("the toolbar is drawn")
        .center();
    harness.click(at, PointerButton::Primary);
    assert!(focused(harness));
    sent(harness);
}

/// S30 to S41: each key of A10 sends its action while the pane has focus, and the pane
/// keeps the focus through arrows and Escape.
#[test]
fn each_key_sends_its_action_while_the_pane_has_focus() {
    let mut harness = harness();
    click_pane(&mut harness);
    let keys = [
        ("J", "row-next"),
        ("ArrowDown", "row-next"),
        ("K", "row-prev"),
        ("ArrowUp", "row-prev"),
        ("L", "step-next"),
        ("ArrowRight", "step-next"),
        ("H", "step-prev"),
        ("ArrowLeft", "step-prev"),
        ("Shift+J", "octave-down"),
        ("Shift+K", "octave-up"),
        ("F", "toggle"),
        ("Shift+L", "extend"),
        ("Shift+H", "shorten"),
        ("/", "filter"),
        ("PageDown", "page-next"),
        ("PageUp", "page-prev"),
        ("[", "a-prev"),
        ("]", "a-next"),
        ("Shift+[", "b-prev"),
        ("Shift+]", "b-next"),
        ("R", "loop"),
        ("S", "solo"),
        ("Space", "play"),
        ("Shift+Space", "stop"),
        ("Escape", "cancel"),
        ("Ctrl+Z", "undo"),
    ];
    for (text, name) in keys {
        press(&mut harness, text, false);
        assert_eq!(sent(&mut harness), [action(name)], "{text}");
        assert!(focused(&harness), "{text} took the focus away");
    }
}

/// S41: a held move repeats; a held toggle does not.
#[test]
fn moves_repeat_and_other_keys_do_not() {
    let mut harness = harness();
    click_pane(&mut harness);
    press(&mut harness, "J", true);
    press(&mut harness, "PageDown", true);
    let twice = |name| [action(name), action(name)];
    assert_eq!(
        sent(&mut harness),
        [twice("row-next"), twice("page-next")].concat()
    );
    for (text, name) in [
        ("F", "toggle"),
        ("Shift+L", "extend"),
        ("R", "loop"),
        ("Ctrl+Z", "undo"),
    ] {
        press(&mut harness, text, true);
        assert_eq!(sent(&mut harness), [action(name)], "{text}");
    }
}

#[test]
fn keys_do_nothing_while_the_editor_has_focus_and_work_after_f6() {
    let mut harness = harness();
    let editor = egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    press(&mut harness, "J", false);
    assert_eq!(sent(&mut harness), Vec::<String>::new());
    press(&mut harness, "F6", false);
    harness.settle(DEFAULT);
    assert!(focused(&harness));
    press(&mut harness, "J", false);
    assert_eq!(sent(&mut harness), [action("row-next")]);
}

/// S39, S62: Escape drops a drag in progress instead of reaching the pane.
#[test]
fn escape_drops_a_drag_and_sends_nothing() {
    let mut harness = harness();
    click_pane(&mut harness);
    let pane = harness.editor.clip_panes.steps.get_mut(&key()).unwrap();
    pane.gesture = Some(Gesture::Draw(vec![(60, 0)]));
    let escape = |pressed| Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    harness.frame(DEFAULT, vec![escape(true)]);
    let pane = &harness.editor.clip_panes.steps[&key()];
    assert_eq!(pane.gesture, None);
    harness.frame(DEFAULT, vec![escape(false)]);
    assert_eq!(sent(&mut harness), Vec::<String>::new());
}

/// S80, S83: `openExtension` with a track, a measure and the rows to list selects them; a track picked in
/// the GUI is sent to `repl.stepSequencer` once.
#[test]
fn the_opened_track_and_measure_and_a_picked_track_reach_the_script() {
    let mut harness = harness();
    crate::script_ui::enable(true);
    let open = |input| {
        let request = serde_json::json!({"view": NAME, "instance": "steps", "input": input});
        crate::script_ui::dispatch("ui.openExtension", &request)
    };
    assert!(open(serde_json::json!({"trackId": "t2", "measure": 0})).is_err());
    open(serde_json::json!({"trackId": "t2", "measure": 3, "notes": [[36, "kick"]]})).unwrap();
    harness.settle(DEFAULT);
    assert_eq!(
        sent(&mut harness),
        [
            "repl.stepSequencer.select(\"steps\", {\"measure\":3,\"notes\":[[36,\"kick\"]],\"trackId\":\"t2\"})"
        ]
    );
    assert_eq!(harness.editor.clip_panes.track(&key()), Some("t2"));
    crate::script_ui::enable(false);

    (harness.editor.clip_panes.selections).insert(key(), "t5".into());
    harness.settle(DEFAULT);
    assert_eq!(
        sent(&mut harness),
        ["repl.stepSequencer.select(\"steps\", {\"trackId\":\"t5\"})"]
    );
}

/// A5, A6, S72: the pane keeps its measure, row set and zoom with its track in the saved
/// inputs, takes them back when they are loaded, and a cancelled layout preview restores them.
#[test]
fn the_measure_rows_and_zoom_are_kept_with_the_track() {
    use crate::gui::pane_inputs::{Inputs, Place, write_layout};
    use ::step_sequencer::pane_model::view::{Kept, keep, kept};
    let mut harness = harness();
    let saved = |measure| Kept::new(measure, "scale".into(), 1.5).unwrap();
    let place = Place {
        track: 0,
        port: None,
        step: Some(saved(3)),
    };
    harness
        .editor
        .load_input_places(Inputs::from([(key(), place.clone())]));
    assert_eq!(kept("steps"), Some(saved(3)));
    harness.settle(DEFAULT);
    let layout = harness.editor.layout.clone();
    let places = harness.editor.input_places(&layout);
    assert_eq!(places.get(&key()), Some(&place));
    let written = write_layout(&places);
    assert!(
        written.contains("measure = 3") && written.contains("rows = \"scale\""),
        "{written}"
    );

    let before = harness.editor.input_selections();
    keep("steps", &Kept::new(4, "chromatic".into(), 2.0).unwrap());
    assert_eq!(kept("steps").map(|k| k.measure), Some(4));
    harness.editor.restore_input_selections(before);
    assert_eq!(kept("steps"), Some(saved(3)));
}

/// Until its track has a MIDI clip, the pane of the `drum pattern` button, which the dock
/// keeps across restarts, is drawn without the error any other pane shows there.
#[test]
fn the_drum_pattern_pane_waits_for_its_clip_without_an_error() {
    let errors = |instance: &str, clips: serde_json::Value| {
        let enabled = [NAME.to_owned()];
        let mut harness = Harness::with_extensions(&enabled);
        let layout = LAYOUT.replace("\"steps\"", &format!("\"{instance}\""));
        harness.editor.layout = file::read(&layout, &enabled).unwrap();
        let pane = (NAME.to_owned(), Some(instance.to_owned()));
        (harness.editor.clip_panes.selections).insert(pane, "t1".into());
        let timeline = serde_json::json!({"state": {"tempo": 120.0}, "sampleRate": 48000,
            "view": {"tempos": [], "signatures": [], "tracks": []},
            "tracks": [{"trackIndex": 0, "trackId": "t1", "nodes": [], "graph": [],
                "clips": clips}]});
        harness.editor.timeline = Some(timeline.into());
        harness.settle(DEFAULT);
        harness.text_rects("Measure 1 is outside the clip").len()
    };
    let none = serde_json::json!([]);
    // Half a measure, which is no measure to show.
    let short = serde_json::json!([{"clipId": "c1", "clipType": "midi", "positionSamples": 0,
        "durationSamples": 48000, "sourceOffsetSamples": 0, "tempo": 120.0,
        "tickResolution": 480, "midi": {"events": []}}]);
    assert_eq!(errors("drum-pattern", none.clone()), 0);
    assert_eq!(errors("drum-pattern", short), 1);
    assert_eq!(errors("other", none), 1);
}

/// `?`, with the Shift that types it, and `F1` open the step sequencer's page of keys while
/// the pane has focus; the pane is sent nothing.
#[test]
fn question_mark_and_f1_show_the_step_sequencer_page() {
    let mut harness = harness();
    let page = crate::i18n::t("help_step_toggle");
    click_pane(&mut harness);
    assert!(crate::gui::clip_panes::step_sequencer_focused(&harness.ctx));
    for text in ["Shift+?", "F1"] {
        press(&mut harness, text, false);
        harness.settle(DEFAULT);
        assert!(harness.text(page).is_some(), "{text} showed no page");
        assert_eq!(sent(&mut harness), Vec::<String>::new(), "{text}");
        press(&mut harness, "Escape", false);
        harness.settle(DEFAULT);
        assert!(harness.text(page).is_none(), "Escape left the page open");
        // The modal may have taken the focus; a click gives it back.
        if !focused(&harness) {
            click_pane(&mut harness);
        }
        sent(&mut harness);
    }
}
