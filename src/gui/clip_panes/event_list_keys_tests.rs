//! The event list's keys come from the `[event_list]` table of `keybinds.toml`: a key
//! written there moves the cursor, and the key it replaced no longer does. `Enter` and
//! `Shift+Enter` hear nothing, as in cat-smf-editor, where a move already hears its row.
//! `Ctrl+ArrowDown`/`Ctrl+ArrowUp` move by measures and play the landing one, as `l`/`h`.
//! `F6` brings the focus into the pane, as into a step sequencer pane.
use super::event_list_keys;
use crate::gui::dock::global_keys_tests::{
    click_event_list, event_cursor, harness, harness_with, notes_timeline, press_text,
};
use crate::gui::dock::harness::{Harness, DEFAULT};
use crate::keybinds;

const EVENTS: &str = crate::extension::EVENT_LIST;
use eframe::egui::PointerButton;

#[test]
fn a_key_rewritten_in_keybinds_toml_moves_the_event_list_cursor() {
    let from = r#"event_list_row_next = ["J", "ArrowDown"]"#;
    let to = r#"event_list_row_next = ["N", "ArrowDown"]"#;
    keybinds::with_replaced(from, to, || {
        let mut harness = harness();
        click_event_list(&mut harness);
        let top = event_cursor(&harness);
        press_text(&mut harness, "J", "j");
        assert_eq!(event_cursor(&harness), top, "j no longer moves the cursor");
        press_text(&mut harness, "N", "n");
        assert!(event_cursor(&harness) > top, "n moves the cursor down");
    });
}

/// The harness has no engine, so a note sent to hear shows the pane's error instead; a key
/// that sends nothing leaves the error empty.
#[test]
fn enter_and_shift_enter_on_a_note_hear_nothing() {
    let mut harness = harness();
    click_event_list(&mut harness);
    harness.editor.error.clear();
    for key in ["Enter", "Shift+Enter"] {
        let event = |pressed| keybinds::key_event(key, pressed).unwrap();
        harness.frame(DEFAULT, vec![event(true)]);
        harness.frame(DEFAULT, vec![event(false)]);
        harness.settle(DEFAULT);
        assert_eq!(harness.editor.error, "", "{key} sent notes to hear");
    }
    // A move by a row still hears its note, so the check above can see a sound.
    press_text(&mut harness, "J", "j");
    assert_ne!(harness.editor.error, "", "j sent no note to hear");
}

/// The top of the cursor's outline after a click on the row of `name`.
fn row_top(harness: &mut Harness, name: &str) -> f32 {
    let row = harness
        .text(name)
        .unwrap_or_else(|| panic!("{name} is listed"));
    harness.click(row.center(), PointerButton::Primary);
    event_cursor(harness)
}

/// A clip with rows in three measures of 4/4 at 120 BPM (2 s each): C4 and D4 in the first,
/// E4 and F4 in the second, G4 in the third. Each move lands on the first row of the next or
/// previous measure and plays that measure to its end; the ends do not move further.
#[test]
fn ctrl_arrows_move_by_measures_and_play_the_landing_one() {
    let measure = 96000;
    let notes = [
        (0, 60),
        (measure / 2, 62),
        (measure, 64),
        (measure * 3 / 2, 65),
        (measure * 2, 67),
    ];
    let mut harness = harness_with(notes_timeline(&notes, measure * 3));
    let [_, e4, g4, c4] = ["C4", "E4", "G4", "C4"].map(|name| row_top(&mut harness, name));
    let steps = [
        ("Ctrl+ArrowDown", e4, 4.0),
        ("Ctrl+ArrowDown", g4, 6.0),
        ("Ctrl+ArrowDown", g4, 6.0),
        ("Ctrl+ArrowUp", e4, 4.0),
        ("Ctrl+ArrowUp", c4, 2.0),
    ];
    for (key, top, end) in steps {
        let event = |pressed| keybinds::key_event(key, pressed).unwrap();
        harness.frame(DEFAULT, vec![event(true)]);
        harness.frame(DEFAULT, vec![event(false)]);
        harness.settle(DEFAULT);
        assert_eq!(event_cursor(&harness), top, "{key} lands on the wrong row");
        let ending = harness.editor.clip_panes.ending_seconds();
        assert_eq!(ending, Some(end), "{key} plays another measure");
    }
}

/// `F6` steps the focus through the panes from the editor's into the event list, as into a
/// step sequencer pane, and the event list's keys then reach it.
#[test]
fn f6_from_the_editor_reaches_the_event_list_and_its_keys_work() {
    let mut harness = harness();
    let editor = eframe::egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    let focus = event_list_keys::focus_id(EVENTS, Some("events"));
    let focused = |harness: &Harness| harness.ctx.memory(|memory| memory.has_focus(focus));
    let mut presses = 0;
    while !focused(&harness) && presses < 3 {
        let event = |pressed| keybinds::key_event("F6", pressed).unwrap();
        harness.frame(DEFAULT, vec![event(true)]);
        harness.frame(DEFAULT, vec![event(false)]);
        harness.settle(DEFAULT);
        presses += 1;
    }
    assert!(focused(&harness), "F6 never gave the event list focus");
    // The pane has no cursor yet, so the first `j` puts it on the first row.
    press_text(&mut harness, "J", "j");
    let first = event_cursor(&harness);
    press_text(&mut harness, "J", "j");
    assert!(event_cursor(&harness) > first, "j moved the cursor down");
}

/// A click on the event list's blank area below its rows gives the pane focus, and `Space`
/// then plays, from the start while no row has the cursor.
#[test]
fn a_click_below_the_rows_takes_focus_and_space_plays() {
    let mut harness = harness();
    let editor = eframe::egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    let e4 = harness.text("E4").expect("the event list lists E4");
    harness.click(
        e4.center() + eframe::egui::vec2(0.0, 200.0),
        PointerButton::Primary,
    );
    let focus = event_list_keys::focus_id(EVENTS, Some("events"));
    assert!(
        harness.ctx.memory(|memory| memory.has_focus(focus)),
        "the click left the focus at {:?}",
        harness.ctx.memory(|memory| memory.focused())
    );
    // The harness has no engine, so the play sent shows the pane's error.
    harness.editor.error.clear();
    let event = |pressed| keybinds::key_event("Space", pressed).unwrap();
    harness.frame(DEFAULT, vec![event(true)]);
    harness.frame(DEFAULT, vec![event(false)]);
    harness.settle(DEFAULT);
    assert_ne!(harness.editor.error, "", "Space sent no play");
}

/// `F1` opens the event list's page of keys while the pane has focus: a click on a row
/// makes it the focused event list, and the editor taking the focus back ends that.
#[test]
fn a_click_makes_the_event_list_the_focus_f1_reads() {
    let mut harness = harness();
    let focused = |harness: &Harness| event_list_keys::focused(&harness.ctx);
    assert!(!focused(&harness));
    click_event_list(&mut harness);
    harness.settle(DEFAULT);
    assert!(focused(&harness));
    let editor = eframe::egui::Id::unique("script_text");
    harness
        .ctx
        .memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    assert!(!focused(&harness));
}
