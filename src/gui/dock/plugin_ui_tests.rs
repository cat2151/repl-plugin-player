//! Panes of a made-up list of open editors, without an engine.
use super::super::{
    harness::{DEFAULT, Harness},
    plugin_ui_regression::{active, hide_behind_neighbour},
};
use super::*;
use eframe::egui::{Event, PointerButton};

const SURGE: Pane = Pane::PluginUi(7);

fn ui(instance: i32, title: &str, show_serial: i64) -> PluginUi {
    PluginUi {
        instance,
        title: title.into(),
        show_serial,
        hwnd: 0,
        width: 600,
        height: 300,
    }
}

fn surge(show_serial: i64) -> PluginUi {
    ui(7, "Surge XT (CLAP)", show_serial)
}

impl Harness {
    fn list(&mut self, open: &[PluginUi]) {
        self.editor.plugin_uis.update(open);
        self.settle(DEFAULT);
    }

    /// Clicks the × right of the tab's title.
    fn close_tab(&mut self, title: &str) {
        // An embedded window has its own title above the tab's.
        let tab = self.text_rects(title).pop().expect("a tab with the title");
        let close = egui::pos2(tab.right() + 10.0, tab.center().y);
        self.click(close, PointerButton::Primary);
    }
}

#[test]
fn a_listed_editor_gets_a_window_docks_floats_and_goes_with_the_list() {
    let mut harness = Harness::new();
    harness.settle(DEFAULT);
    harness.list(&[surge(1)]);
    assert_eq!(harness.editor.layout.floating_panes(), [SURGE]);
    assert!(harness.text("Surge XT (CLAP)").is_some());

    harness.dock().unwrap();
    assert!(harness.in_tree(&SURGE) && harness.editor.layout.floating.is_empty());
    let saved = super::super::file::write(&harness.editor.layout);
    let without = {
        let mut harness = Harness::new();
        harness.settle(DEFAULT);
        super::super::file::write(&harness.editor.layout)
    };
    let tabs = |text: &str| text.matches("view =").count();
    assert_eq!(tabs(&saved), tabs(&without), "{saved}");
    assert!(!saved.contains("Surge"), "{saved}");

    harness.float(&SURGE).unwrap();
    assert!(!harness.in_tree(&SURGE));
    assert_eq!(harness.editor.layout.floating_panes(), [SURGE]);
    let saved = super::super::file::write(&harness.editor.layout);
    assert!(!saved.contains("[[window]]"), "{saved}");

    for dock in [false, true] {
        harness.list(&[surge(1)]);
        if dock {
            harness.dock().unwrap();
        }
        harness.list(&[]);
        assert!(!harness.in_tree(&SURGE) && harness.editor.layout.floating.is_empty());
    }
}

#[test]
fn the_tab_close_button_hides_the_editor_once() {
    let mut harness = Harness::new();
    harness.settle(DEFAULT);
    harness.list(&[surge(1)]);
    harness.close_tab("Surge XT (CLAP)");
    assert_eq!(harness.editor.plugin_uis.closed, [7]);
    assert!(harness.editor.layout.floating.is_empty());
    harness.list(&[ui(9, "Hall (VST3)", 2)]);
    assert_eq!(harness.editor.layout.floating_panes(), [Pane::PluginUi(9)]);
    harness.dock().unwrap();
    harness.close_tab("Hall (VST3)");
    assert_eq!(harness.editor.plugin_uis.closed, [7, 9]);
    assert!(!harness.in_tree(&Pane::PluginUi(9)) && harness.editor.layout.floating.is_empty());
    harness.settle(DEFAULT);
    assert_eq!(harness.editor.plugin_uis.closed, [7, 9]);
}

/// Draws the OS windows as eframe does, at their inner size; the one of `SURGE` is asked
/// to close once `CLOSING` is set.
fn real_windows(harness: &Harness) {
    harness.ctx.set_embed_viewports(false);
    egui::Context::set_immediate_viewport_renderer(|ctx, viewport| {
        let id = viewport.ids.this;
        let mut info = egui::ViewportInfo::default();
        if CLOSING.get() && id == SURGE.viewport() {
            info.events.push(egui::ViewportEvent::Close);
        }
        let size = viewport.builder.inner_size.unwrap();
        let input = egui::RawInput {
            viewport_id: id,
            viewports: std::iter::once((id, info)).collect(),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let mut contents = viewport.viewport_ui_cb;
        let output = ctx.run_ui(input, |ui| contents(ui));
        output.drop_without_applying_deltas();
    });
}

thread_local! {
    static CLOSING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[test]
fn the_window_fits_the_editor_and_its_close_button_hides_the_editor_once() {
    let mut harness = Harness::new();
    harness.settle(DEFAULT);
    real_windows(&harness);
    harness.list(&[surge(1)]);
    let tiles = &harness.editor.layout.floating[0].tree.tiles;
    let shown = tiles
        .find_pane(&SURGE)
        .and_then(|id| tiles.rect(id))
        .unwrap();
    println!("a 600x300 editor has {shown:?}");
    let spare = shown.size() - egui::vec2(600.0, 300.0);
    assert!(
        spare.min_elem() >= 0.0 && spare.max_elem() < 8.0,
        "{shown:?}"
    );

    CLOSING.set(true);
    harness.frame(DEFAULT, vec![]);
    CLOSING.set(false);
    harness.settle(DEFAULT);
    assert_eq!(harness.editor.plugin_uis.closed, [7]);
    assert!(!harness.in_tree(&SURGE) && harness.editor.layout.floating.is_empty());
}

#[test]
fn physical_pixels_become_points_of_the_window() {
    let mut uis = PluginUis::default();
    uis.update(&[surge(1)]);
    let size = |scale| uis.window_size(7, scale).unwrap() - CHROME;
    assert_eq!(size(1.0), egui::vec2(600.0, 300.0));
    assert_eq!(size(1.5), egui::vec2(400.0, 200.0));
}

#[test]
fn an_editor_asked_for_again_comes_to_the_front_once() {
    let mut harness = Harness::new();
    harness.settle(DEFAULT);
    harness.list(&[surge(1)]);
    harness.dock().unwrap();
    hide_behind_neighbour(&mut harness, &SURGE).unwrap();
    harness.list(&[surge(1)]);
    assert!(!active(&harness, &SURGE));
    harness.list(&[surge(2)]);
    assert!(active(&harness, &SURGE));
    hide_behind_neighbour(&mut harness, &SURGE).unwrap();
    harness.frame(DEFAULT, Vec::<Event>::new());
    assert!(!active(&harness, &SURGE));
}

#[test]
fn editors_of_the_same_plugin_have_titles_of_their_own() {
    let mut harness = Harness::new();
    harness.settle(DEFAULT);
    harness.list(&[
        surge(1),
        ui(8, "Surge XT (CLAP)", 2),
        ui(9, "Hall (CLAP)", 3),
    ]);
    let labels = harness.editor.labels(&harness.editor.layout);
    let title = |instance| labels[&Pane::PluginUi(instance)].as_str();
    assert_eq!(title(7), "Surge XT (CLAP) #7");
    assert_eq!(title(8), "Surge XT (CLAP) #8");
    assert_eq!(title(9), "Hall (CLAP)");
}

#[test]
fn closing_all_panes_closes_the_editors_not_shown_by_the_same_cell() {
    crate::script_ui::enable(true);
    let close_all = || {
        crate::script_ui::dispatch("ui.closeAllPanes", &serde_json::json!({})).unwrap();
    };
    let mut harness = Harness::new();
    harness.settle(DEFAULT);
    harness.list(&[surge(1), ui(9, "Hall (CLAP)", 2)]);
    close_all();
    harness.list(&[surge(3), ui(9, "Hall (CLAP)", 2)]);
    assert_eq!(harness.editor.plugin_uis.closed, [9]);
    assert_eq!(harness.editor.layout.floating_panes(), [SURGE]);
    crate::script_ui::enable(false);
}

#[test]
fn another_layout_keeps_the_editor_where_it_is() {
    let read = |text| super::super::file::read(text, &[]).unwrap();
    for dock in [false, true] {
        let mut harness = Harness::new();
        harness.settle(DEFAULT);
        harness.list(&[surge(1)]);
        if dock {
            harness.dock().unwrap();
        }
        let next = read("[root]\nview = \"editor\"\n");
        super::super::persist::apply(&mut harness.editor.layout, next);
        harness.settle(DEFAULT);
        assert_eq!(harness.in_tree(&SURGE), dock);
        let floating = harness.editor.layout.floating_panes().contains(&SURGE);
        assert_eq!(floating, !dock);
    }
}
