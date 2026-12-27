use super::*;
use crate::{
    extension::{EVENT_LIST, STEP_SEQUENCER},
    gui::{
        clip_panes::{event_list_keys, step_sequencer_focus},
        dock::{
            Float, file,
            harness::{DEFAULT, Harness},
        },
    },
    keybinds,
};
use egui::{Event, RawInput, Rect};
use std::cell::RefCell;

const CODE: &str = "\tlet a = 1;";

thread_local! {
    /// The input of the dock window in its next frame.
    static FLOAT_EVENTS: RefCell<Vec<Event>> = RefCell::default();
}

fn editor_id() -> egui::Id {
    egui::Id::unique("script_text")
}

fn harness(root: &str) -> Harness {
    let enabled = [STEP_SEQUENCER.to_owned(), EVENT_LIST.to_owned()];
    let mut h = Harness::with_extensions(&enabled);
    h.editor.layout = file::read(&format!("[root]\n{root}"), &enabled).unwrap();
    h.editor.code = CODE.into();
    h.editor.startup.update(true, false);
    h.settle(DEFAULT);
    h
}

fn focus_editor(h: &mut Harness) {
    h.ctx.memory_mut(|memory| memory.request_focus(editor_id()));
    h.settle(DEFAULT);
    assert_eq!(focused(h), Some(editor_id()));
}

fn focused(h: &Harness) -> Option<egui::Id> {
    h.ctx.memory(|memory| memory.focused())
}

fn stroke(key: &str) -> [Event; 2] {
    [true, false].map(|pressed| keybinds::key_event(key, pressed).unwrap())
}

fn press(h: &mut Harness, key: &str) {
    for event in stroke(key) {
        h.frame(DEFAULT, vec![event]);
    }
    h.settle(DEFAULT);
}

/// The pane is the active tab of a group on screen.
fn shown(h: &Harness, pane: &Pane) -> bool {
    shown_in(&h.editor.layout.tree, pane)
}

fn shown_in(tree: &Tree<Pane>, pane: &Pane) -> bool {
    geometry::groups(tree)
        .iter()
        .any(|group| group.active_pane == *pane)
}

#[test]
fn the_key_shows_the_next_tab_and_comes_back_to_the_caret() {
    let mut h = harness(r#"tabs = [{ view = "editor", active = true }, { view = "console" }]"#);
    focus_editor(&mut h);
    h.frame(DEFAULT, vec![Event::Text("x".into())]);
    let typed = h.editor.code.clone();
    assert_eq!(typed.len(), CODE.len() + 1);
    press(&mut h, "Ctrl+Tab");
    assert!(shown(&h, &Pane::Console));
    assert_eq!(focused(&h), None);
    assert_eq!(h.editor.code, typed);
    press(&mut h, "Ctrl+Tab");
    assert!(shown(&h, &Pane::Editor));
    assert_eq!(focused(&h), Some(editor_id()));
    h.frame(DEFAULT, vec![Event::Text("y".into())]);
    assert_eq!(h.editor.code, typed.replacen('x', "xy", 1));
}

#[test]
fn both_keys_go_around_three_tabs_without_touching_the_indentation() {
    let mut h = harness(
        r#"tabs = [{ view = "editor", active = true }, { view = "console" }, { view = "log" }]"#,
    );
    focus_editor(&mut h);
    for (key, order) in [
        ("Ctrl+Tab", [Pane::Console, Pane::Log, Pane::Editor]),
        ("Ctrl+Shift+Tab", [Pane::Log, Pane::Console, Pane::Editor]),
    ] {
        for pane in order {
            press(&mut h, key);
            assert!(shown(&h, &pane), "{key}: {pane:?}");
            assert_eq!(h.editor.code, CODE);
        }
    }
}

#[test]
fn the_focused_group_switches_wherever_the_pointer_is() {
    let mut h = harness(
        r#"row = [
            { width = 1, tabs = [{ view = "editor", active = true }, { view = "console" }] },
            { width = 1, tabs = [{ view = "main", active = true }, { view = "log" }] },
        ]"#,
    );
    focus_editor(&mut h);
    let right = {
        let tiles = &h.editor.layout.tree.tiles;
        tiles.rect(tiles.find_pane(&Pane::Main).unwrap()).unwrap()
    };
    h.frame(DEFAULT, vec![Event::PointerMoved(right.center())]);
    press(&mut h, "Ctrl+Tab");
    assert!(shown(&h, &Pane::Console) && shown(&h, &Pane::Main));
    press(&mut h, "F6");
    press(&mut h, "Ctrl+Tab");
    assert!(shown(&h, &Pane::Console) && shown(&h, &Pane::Log));
}

#[test]
fn panes_with_keys_of_their_own_take_the_focus_and_pass_the_key_on() {
    let mut h = harness(
        r#"tabs = [
            { view = "editor", active = true },
            { view = "builtin/step-sequencer", instance = "steps" },
            { view = "builtin/event-list", instance = "events" },
        ]"#,
    );
    focus_editor(&mut h);
    let steps = (STEP_SEQUENCER.to_owned(), Some("steps".to_owned()));
    for id in [
        step_sequencer_focus(&steps),
        event_list_keys::focus_id(EVENT_LIST, Some("events")),
        editor_id(),
    ] {
        press(&mut h, "Ctrl+Tab");
        assert_eq!(focused(&h), Some(id));
    }
    assert_eq!(h.editor.code, CODE);
}

#[test]
fn a_group_of_one_tab_inside_a_tab_switches_the_outer_tabs() {
    let mut h = harness(
        r#"tabs = [
            { view = "editor", active = true },
            { column = [{ height = 1, view = "console" }, { height = 1, view = "log" }] },
        ]"#,
    );
    focus_editor(&mut h);
    press(&mut h, "Ctrl+Tab");
    assert!(shown(&h, &Pane::Console) && shown(&h, &Pane::Log));
    press(&mut h, "F6");
    press(&mut h, "Ctrl+Tab");
    assert!(shown(&h, &Pane::Editor));
    assert_eq!(focused(&h), Some(editor_id()));
}

#[test]
fn a_lone_tab_swallows_the_keys_and_plain_tab_still_indents() {
    let mut h = harness(r#"view = "editor""#);
    focus_editor(&mut h);
    for key in ["Ctrl+Tab", "Ctrl+Shift+Tab"] {
        press(&mut h, key);
        assert_eq!(h.editor.code, CODE, "{key}");
        assert_eq!(focused(&h), Some(editor_id()));
    }
    press(&mut h, "Tab");
    assert_eq!(h.editor.code.matches('\t').count(), 2);
    h.ctx
        .memory_mut(|memory| memory.surrender_focus(editor_id()));
    h.settle(DEFAULT);
    let code = h.editor.code.clone();
    press(&mut h, "Tab");
    assert_eq!(focused(&h), Some(editor_id()));
    assert_eq!(h.editor.code, code);
}

#[test]
fn a_dock_window_with_the_os_focus_switches_its_own_tabs() {
    let mut h = harness(r#"tabs = [{ view = "editor", active = true }, { view = "console" }]"#);
    let id = Pane::Main.viewport();
    let tree = Tree::new_tabs(Float::tree_id(id), vec![Pane::Main, Pane::Log]);
    h.editor.layout.floating.push(Float { id, tree });
    h.ctx.set_embed_viewports(false);
    egui::Context::set_immediate_viewport_renderer(|ctx, viewport| {
        let id = viewport.ids.this;
        let input = RawInput {
            viewport_id: id,
            viewports: std::iter::once((id, egui::ViewportInfo::default())).collect(),
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            events: FLOAT_EVENTS.take(),
            ..Default::default()
        };
        let mut contents = viewport.viewport_ui_cb;
        ctx.run_ui(input, |ui| contents(ui))
            .drop_without_applying_deltas();
    });
    h.settle(DEFAULT);
    assert!(shown_in(&h.editor.layout.floating[0].tree, &Pane::Main));
    for pane in [Pane::Log, Pane::Main] {
        for event in stroke("Ctrl+Tab") {
            FLOAT_EVENTS.set(vec![event]);
            h.frame(DEFAULT, vec![]);
        }
        h.settle(DEFAULT);
        assert!(shown_in(&h.editor.layout.floating[0].tree, &pane));
        assert!(shown(&h, &Pane::Editor));
    }
}
