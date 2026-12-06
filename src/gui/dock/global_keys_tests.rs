//! The `snippets` key of `keybinds.toml` opens the Snippets window wherever the focus is:
//! in the editor, in no widget, in a step sequencer pane or in an event list pane, and
//! whether the editor's tab is shown or another tab of its group is. A pane with focus
//! still gets its own keys first.
use super::{
    file,
    harness::{Harness, DEFAULT},
};
use crate::gui::clip_panes::step_sequencer_focus;
use crate::keybinds::{self, Command};
use eframe::egui::{self, epaint::Shape, Color32, Event, PointerButton, Rect};
use serde_json::json;

const STEPS: &str = crate::extension::STEP_SEQUENCER;
const EVENTS: &str = crate::extension::EVENT_LIST;
const LAYOUT: &str = r#"
[root]
row = [
  { width = 1, tabs = [
    { view = "editor", active = true },
    { view = "main" },
  ] },
  { width = 1, view = "builtin/step-sequencer", instance = "steps" },
  { width = 1, view = "builtin/event-list", instance = "events" },
]
"#;

fn steps_key() -> (String, Option<String>) {
    (STEPS.to_owned(), Some("steps".to_owned()))
}

fn events_key() -> (String, Option<String>) {
    (EVENTS.to_owned(), Some("events".to_owned()))
}

/// A timeline with one track whose clip holds a C4 and an E4, listed by the event list.
fn timeline() -> serde_json::Value {
    notes_timeline(&[(0, 60), (24000, 64)], 96000)
}

/// A timeline at 120 BPM in 4/4 (a measure is 96000 samples) with one track whose clip of
/// `samples` holds each `(sample, key)` note-on, a quarter of a second long.
pub(in crate::gui) fn notes_timeline(notes: &[(u32, u32)], samples: u32) -> serde_json::Value {
    let note = |sample: u32, words: [u32; 2]| json!({"sample": sample, "words": words});
    let on = |pitch: u32| [0x4090_0000 | pitch << 8, 0xC800_0000];
    let off = |pitch: u32| [0x4080_0000 | pitch << 8, 0];
    let events: Vec<_> = notes
        .iter()
        .flat_map(|&(at, key)| [note(at, on(key)), note(at + 12000, off(key))])
        .collect();
    let clip = json!({"clipId": "track_0::clip_1", "clipType": "midi",
        "positionSamples": 0, "durationSamples": samples, "sourceOffsetSamples": 0,
        "muted": false});
    json!({"sampleRate": 48000, "state": {"tempo": 120},
        "tracks": [{"trackIndex": 0, "trackId": "t0", "nodes": [], "clips": [clip]}],
        "view": {"tempos": [], "signatures": [{"seconds": 0, "numerator": 4, "denominator": 4}],
            "tracks": [{"trackId": "t0", "clips": [
                {"clipId": "track_0::clip_1", "events": events}]}]}})
}

pub(in crate::gui) fn harness() -> Harness {
    harness_with(timeline())
}

/// [`harness`] with the event list showing the first track of `timeline`.
pub(in crate::gui) fn harness_with(timeline: serde_json::Value) -> Harness {
    let enabled = [STEPS.to_owned(), EVENTS.to_owned()];
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.layout = file::read(LAYOUT, &enabled).unwrap();
    harness.editor.timeline = Some(timeline.into());
    (harness.editor.clip_panes.selections).insert(events_key(), "t0".into());
    // The engine is ready, as `App::ui` finds it after startup.
    harness.editor.startup.update(true, false);
    harness.settle(DEFAULT);
    harness
}

fn focused(harness: &Harness) -> Option<egui::Id> {
    harness.ctx.memory(|memory| memory.focused())
}

/// Presses and releases the key of `command`, then lets the frames settle.
fn press(harness: &mut Harness, command: Command) {
    let text = keybinds::text(command);
    let event = |pressed| keybinds::key_event(text, pressed).unwrap();
    harness.frame(DEFAULT, vec![event(true)]);
    harness.frame(DEFAULT, vec![event(false)]);
    harness.settle(DEFAULT);
}

/// The window is open and drawn: its filter's label is on screen.
fn opens_snippets(harness: &mut Harness) -> bool {
    press(harness, Command::Snippets);
    harness.editor.script_editor.snippets_open() && harness.text(crate::i18n::t("m024")).is_some()
}

#[test]
fn snippets_open_while_the_editor_has_focus() {
    let mut harness = harness();
    let editor = egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    assert_eq!(focused(&harness), Some(editor));
    assert!(opens_snippets(&mut harness));
}

fn drop_focus(harness: &mut Harness) {
    if let Some(id) = focused(harness) {
        harness.ctx.memory_mut(|memory| memory.surrender_focus(id));
    }
    harness.settle(DEFAULT);
}

/// Shows the main tab in place of the editor's, as a click on its title does.
fn hide_editor_tab(harness: &mut Harness) {
    harness
        .click_text(crate::i18n::t("m001"), PointerButton::Primary)
        .unwrap();
}

fn click_step_sequencer(harness: &mut Harness) {
    let at = harness
        .text("meas. 1")
        .expect("the toolbar is drawn")
        .center();
    harness.click(at, PointerButton::Primary);
    assert_eq!(focused(harness), Some(step_sequencer_focus(&steps_key())));
}

/// The step sequencer's `J` (`step_sequencer_row_next`) reaches its pane.
fn step_sequencer_takes_its_key(harness: &mut Harness) {
    let pane = harness.editor.clip_panes.steps.get_mut(&steps_key());
    pane.map(|pane| pane.sent.clear())
        .expect("the pane is open");
    press_text(harness, "J", "j");
    let sent = &harness.editor.clip_panes.steps[&steps_key()].sent;
    assert_eq!(sent, &[r#"repl.stepSequencer.do("steps", "row-next")"#]);
}

/// The top of the event list's cursor: the outline of a row, as cat-smf-editor's.
pub(in crate::gui) fn event_cursor(harness: &Harness) -> f32 {
    fn find(shape: &Shape, found: &mut Vec<Rect>) {
        match shape {
            Shape::Rect(rect)
                if rect.stroke.color == Color32::LIGHT_BLUE
                    && rect.fill == Color32::TRANSPARENT =>
            {
                found.push(rect.rect)
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| find(shape, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    for shape in harness.shapes() {
        find(&shape.shape, &mut found);
    }
    assert_eq!(found.len(), 1, "one cursor row is outlined");
    found[0].top()
}

/// The event list's `j` moves its cursor down a row.
fn event_list_takes_its_key(harness: &mut Harness) {
    let before = event_cursor(harness);
    press_text(harness, "J", "j");
    assert!(event_cursor(harness) > before, "j moved the cursor down");
}

/// Presses and releases `key` with the text it types, as a real keyboard does.
pub(in crate::gui) fn press_text(harness: &mut Harness, key: &str, text: &str) {
    let event = |pressed| keybinds::key_event(key, pressed).unwrap();
    harness.frame(DEFAULT, vec![event(true), Event::Text(text.into())]);
    harness.frame(DEFAULT, vec![event(false)]);
    harness.settle(DEFAULT);
}

pub(in crate::gui) fn click_event_list(harness: &mut Harness) {
    let c4 = harness
        .text("C4")
        .expect("the event list lists C4")
        .center();
    harness.click(c4, PointerButton::Primary);
    let pane = focused(harness).expect("a click on a row gives the pane focus");
    assert_ne!(pane, egui::Id::unique("script_text"));
    assert_ne!(pane, step_sequencer_focus(&steps_key()));
}

#[test]
fn snippets_open_while_no_widget_has_focus() {
    let mut harness = harness();
    drop_focus(&mut harness);
    assert_eq!(focused(&harness), None);
    assert!(opens_snippets(&mut harness));
}

#[test]
fn snippets_open_while_a_step_sequencer_pane_has_focus() {
    let mut harness = harness();
    click_step_sequencer(&mut harness);
    step_sequencer_takes_its_key(&mut harness);
    assert!(opens_snippets(&mut harness));
}

#[test]
fn snippets_open_while_an_event_list_pane_has_focus() {
    let mut harness = harness();
    click_event_list(&mut harness);
    event_list_takes_its_key(&mut harness);
    assert!(opens_snippets(&mut harness));
}

#[test]
fn snippets_open_while_the_editor_tab_is_hidden_and_no_widget_has_focus() {
    let mut harness = harness();
    hide_editor_tab(&mut harness);
    drop_focus(&mut harness);
    assert_eq!(focused(&harness), None);
    assert!(opens_snippets(&mut harness));
}

#[test]
fn snippets_open_while_the_editor_tab_is_hidden_and_a_step_sequencer_pane_has_focus() {
    let mut harness = harness();
    hide_editor_tab(&mut harness);
    click_step_sequencer(&mut harness);
    step_sequencer_takes_its_key(&mut harness);
    assert!(opens_snippets(&mut harness));
}

#[test]
fn snippets_open_while_the_editor_tab_is_hidden_and_an_event_list_pane_has_focus() {
    let mut harness = harness();
    hide_editor_tab(&mut harness);
    click_event_list(&mut harness);
    event_list_takes_its_key(&mut harness);
    assert!(opens_snippets(&mut harness));
}

#[test]
fn snippets_open_after_the_editor_pane_was_closed() {
    let mut harness = harness();
    harness
        .click_text("JavaScript", PointerButton::Middle)
        .unwrap();
    harness.settle(DEFAULT);
    assert!(!harness.in_tree(&super::Pane::Editor));
    assert!(opens_snippets(&mut harness));
    assert!(harness.in_tree(&super::Pane::Editor));
}
