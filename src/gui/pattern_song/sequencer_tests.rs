//! The Pattern list beside a Pattern Sequencer in the dock, without an engine: a click on a
//! pattern shows that pattern in the Pattern Sequencer, drawn from the pattern even though
//! another clip holds the head of the same track, and deleting it empties the pane.
use crate::gui::dock::{
    file,
    harness::{DEFAULT, Harness},
};
use eframe::egui::{Color32, PointerButton, Rect, epaint::Shape};
use pattern_song::{Event, MEASURE_TICKS};
use repl_extension_api::pattern_song as api;
use serde_json::json;

const NOTE: Color32 = Color32::from_rgb(166, 226, 46);
const LAYOUT: &str = r#"
[root]
row = [
  { width = 1, view = "builtin/pattern-list", instance = "patterns" },
  { width = 2, view = "builtin/pattern-sequencer", instance = "sequencer" },
]
"#;

fn note(pitch: u32, tick: u64) -> Vec<Event> {
    vec![
        Event {
            tick,
            words: vec![0x4090_0000 | pitch << 8, 0xc800_0000],
        },
        Event {
            tick: tick + MEASURE_TICKS / 16,
            words: vec![0x4080_0000 | pitch << 8, 0],
        },
    ]
}

/// Track `t1`, whose one clip holds A4 at its first step, and patterns 1 (E4 on step 2) and 2
/// (G4 on step 4) on it.
fn harness() -> Harness {
    let enabled = [
        crate::extension::PATTERN_LIST,
        crate::extension::PATTERN_SEQUENCER,
    ]
    .map(str::to_owned);
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.layout = file::read(LAYOUT, &enabled).unwrap();
    let a4 = |tick: u64, on: bool| {
        let status: u32 = if on { 0x4090_0000 } else { 0x4080_0000 };
        json!({"tick": tick, "words": [status | 69 << 8, if on { 100u32 << 25 } else { 0 }]})
    };
    let clip = json!({"clipId": "c1", "clipType": "midi", "positionSamples": 0,
        "durationSamples": 96000, "sourceOffsetSamples": 0, "tempo": 120.0,
        "tickResolution": 480, "midi": {"events": [a4(0, true), a4(120, false)]}});
    let timeline = json!({"state": {"tempo": 120.0}, "sampleRate": 48000,
        "view": {"tempos": [], "signatures": [], "tracks": []},
        "tracks": [{"trackIndex": 0, "trackId": "t1", "nodes": [], "graph": [],
            "clips": [clip]}]});
    harness.editor.timeline = Some(timeline.into());
    let collection = &mut harness.editor.pattern_song.state.collection;
    for (pitch, step) in [(64, 2), (67, 4)] {
        let pattern = collection.create_pattern("t1");
        collection
            .set_events(pattern, note(pitch, step * MEASURE_TICKS / 16))
            .unwrap();
    }
    harness.settle(DEFAULT);
    harness
}

/// The names of the two patterns, in the order they were made.
fn names(harness: &Harness) -> [String; 2] {
    let patterns = &harness.editor.pattern_song.state.collection.patterns;
    [0, 1].map(|i| patterns[i].name.clone())
}

/// The pattern's card in the Pattern list, left of the Pattern Sequencer's toolbar.
fn click_pattern(harness: &mut Harness, name: &str) {
    let cards = harness.text_rects(name);
    let card = cards.iter().min_by(|a, b| a.left().total_cmp(&b.left()));
    let at = card
        .unwrap_or_else(|| panic!("{name} is not drawn"))
        .center();
    harness.click(at, PointerButton::Primary);
    harness.settle(DEFAULT);
}

fn note_bands(harness: &Harness) -> Vec<Rect> {
    fn find(shape: &Shape, found: &mut Vec<Rect>) {
        match shape {
            Shape::Rect(r) if r.fill == NOTE => found.push(r.rect),
            Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    harness
        .shapes()
        .iter()
        .for_each(|s| find(&s.shape, &mut found));
    found
}

/// The name of each row a note band is on.
fn noted_rows(harness: &Harness) -> Vec<&'static str> {
    let bands = note_bands(harness);
    let on = |name: &str| {
        let rows = harness.text_rects(name);
        let row = |r: &Rect| {
            bands
                .iter()
                .any(|b| (b.center().y - r.center().y).abs() < 6.0)
        };
        rows.iter().any(row)
    };
    ["A4", "G4", "E4"]
        .into_iter()
        .filter(|name| on(name))
        .collect()
}

#[test]
fn a_click_on_a_pattern_shows_its_notes_not_the_clip_at_the_track_head() {
    let mut harness = harness();
    let [a, b] = names(&harness);
    assert_eq!(
        note_bands(&harness),
        [],
        "a grid before any pattern was opened"
    );
    for (name, row) in [(&a, "E4"), (&b, "G4"), (&a, "E4")] {
        click_pattern(&mut harness, name);
        assert_eq!(noted_rows(&harness), [row], "after {name}");
        assert_eq!(note_bands(&harness).len(), 1, "after {name}");
        // The toolbar names the track and the pattern.
        assert_eq!(harness.text_rects(name).len(), 2, "{name}");
        assert_eq!(harness.text_rects("Track 0").len(), 2);
    }
}

fn press(harness: &mut Harness, text: &str) {
    let event = |pressed| crate::keybinds::key_event(text, pressed).unwrap();
    harness.frame(DEFAULT, vec![event(true)]);
    harness.frame(DEFAULT, vec![event(false)]);
    harness.settle(DEFAULT);
}

#[test]
fn the_step_sequencer_keys_move_the_cursor_and_f1_shows_only_the_keys_that_act() {
    let mut harness = harness();
    let [a, _] = names(&harness);
    click_pattern(&mut harness, &a);
    // Without an engine the audition fails; the keys below call none.
    harness.editor.error.clear();
    // The pane's toolbar, right of the Pattern list's row of the track.
    let toolbar = (harness.text_rects("Track 0").into_iter())
        .max_by(|a, b| a.left().total_cmp(&b.left()))
        .unwrap();
    harness.click(toolbar.center(), PointerButton::Primary);
    assert!(super::pattern_sequencer_focused(&harness.ctx));
    let cursor = |harness: &Harness| harness.editor.pattern_song.sequencers.cursors()[0];
    let (pitch, step) = cursor(&harness);
    press(&mut harness, "L");
    assert_eq!(cursor(&harness), (pitch, step + 1));
    // The pages of the step sequencer are not this pane's.
    press(&mut harness, "PageDown");
    assert_eq!(cursor(&harness), (pitch, step + 1));
    assert!(harness.editor.error.is_empty(), "{}", harness.editor.error);
    press(&mut harness, "F1");
    assert!(harness.text(crate::i18n::t("help_step_toggle")).is_some());
    assert!(harness.text(crate::i18n::t("help_event_measure")).is_none());
    assert!(harness.text(crate::i18n::t("help_step_loop")).is_none());
}

#[test]
fn patterns_a_script_sends_show_their_first_in_the_pane() {
    let mut harness = harness();
    let [_, b] = names(&harness);
    click_pattern(&mut harness, &b);
    let c4 = |tick: u64, on: bool| {
        let status: u32 = if on { 0x2090_0000 } else { 0x2080_0000 };
        json!({"tick": tick, "words": [status | 60 << 8 | if on { 100 } else { 0 }]})
    };
    let song = json!({"patterns": [{"trackId": "t1", "events": [c4(0, true), c4(120, false)]}],
        "placements": []});
    super::requests::replace(&song).unwrap();
    harness.settle(DEFAULT);
    let first = harness.editor.pattern_song.state.collection.patterns[0].id;
    assert_eq!(harness.editor.pattern_song.sequencers.shown, Some(first));
    let rows = note_bands(&harness)
        .iter()
        .filter(|b| {
            (harness.text_rects("C4").iter()).any(|r| (b.center().y - r.center().y).abs() < 6.0)
        })
        .count();
    assert_eq!((rows, note_bands(&harness).len()), (1, 1));
}

#[test]
fn deleting_the_shown_pattern_empties_the_pane() {
    let mut harness = harness();
    let [a, _] = names(&harness);
    click_pattern(&mut harness, &a);
    assert_eq!(note_bands(&harness).len(), 1);
    let ctx = harness.ctx.clone();
    let shown = harness.editor.pattern_song.sequencers.shown.unwrap();
    (harness.editor).pattern_song_action(&ctx, api::Action::DeletePattern(shown));
    harness.settle(DEFAULT);
    assert_eq!(note_bands(&harness), []);
    assert_eq!(harness.editor.pattern_song.sequencers.shown, None);
    assert!(harness.text("Chord").is_none(), "the toolbar stayed");
}
