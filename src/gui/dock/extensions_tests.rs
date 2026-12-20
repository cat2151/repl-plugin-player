use super::super::{
    collapse::saved,
    harness::{DEFAULT, Harness},
};
use super::*;
use crate::script_ui;
use eframe::egui::{PointerButton, vec2};
use serde_json::json;

#[test]
fn scripts_list_and_close_closable_extension_panes_in_both_trees() {
    let spectrum = "builtin/spectrum";
    let scope = "builtin/scope";
    let enabled = [spectrum.into(), scope.into(), SIGNAL_GRAPH.into()];
    let text = "[root]\ncolumn = [{view = 'editor'}, {view = 'builtin/scope'}, \
        {view = 'builtin/spectrum'}]\n[[window]]\nview = 'builtin/signal-graph'";
    let mut layout = super::super::file::read(text, &enabled).unwrap();
    layout.open_extension(spectrum, "second", false);
    layout.open_extension(scope, "second", false);
    let floating = Pane::ExtensionInstance {
        name: scope.into(),
        id: "second".into(),
    };
    layout.float(layout.tree.tiles.find_pane(&floating).unwrap());
    assert_eq!(
        layout.floating_panes(),
        [Pane::Extension(SIGNAL_GRAPH.into()), floating]
    );

    script_ui::enable(true);
    script_ui::set_extension_panes(layout.extension_instances());
    let list = || script_ui::dispatch("ui.listExtensionPanes", &json!({})).unwrap();
    let close = |view, instance: Option<&str>| {
        script_ui::dispatch(
            "ui.closeExtension",
            &json!({"view": view, "instance": instance}),
        )
        .unwrap();
    };
    assert_eq!(
        list(),
        json!([
            {"view": scope, "instance": null, "closable": false},
            {"view": scope, "instance": "second", "closable": true},
            {"view": SIGNAL_GRAPH, "instance": null, "closable": true},
            {"view": spectrum, "instance": null, "closable": false},
            {"view": spectrum, "instance": "second", "closable": true},
        ])
    );
    close(spectrum, Some("second"));
    close(SIGNAL_GRAPH, None);
    layout.open_requested_extensions();
    assert_eq!(
        layout.extension_instances(),
        HashSet::from([(spectrum, None), (scope, None), (scope, Some("second"))])
    );
    close(scope, Some("second"));
    close(scope, Some("second"));
    close(scope, None);
    layout.open_requested_extensions();
    script_ui::set_extension_panes(layout.extension_instances());
    assert_eq!(
        list(),
        json!([
            {"view": scope, "instance": null, "closable": false},
            {"view": spectrum, "instance": null, "closable": false},
        ])
    );
    assert!(layout.floating.is_empty());
    assert!(layout.tree.tiles.find_pane(&Pane::Editor).is_some());
    script_ui::enable(false);
}

#[test]
fn opening_signal_graph_reuses_the_projects_pane() {
    let enabled = [SIGNAL_GRAPH.to_owned()];
    let mut layout = super::super::initial(&enabled);
    assert!(layout.extension_instances().is_empty());
    layout.dock(Pane::Extension(SIGNAL_GRAPH.into()));
    layout.open_extension(SIGNAL_GRAPH, "signal-graph", false);
    assert_eq!(
        layout.extension_instances(),
        HashSet::from([(SIGNAL_GRAPH, None)])
    );

    let mut layout = super::super::initial(&enabled);
    layout.open_extension(SIGNAL_GRAPH, "signal-graph", false);
    layout.open_extension(SIGNAL_GRAPH, "second", false);
    assert_eq!(
        layout.extension_instances(),
        HashSet::from([(SIGNAL_GRAPH, Some("signal-graph"))])
    );
}

#[test]
fn closing_effect_comparison_reveals_signal_flow_in_its_window() {
    thread_local! {
        static CLOSE: std::cell::Cell<Option<egui::ViewportId>> = const { std::cell::Cell::new(None) };
    }
    egui::Context::set_immediate_viewport_renderer(|ctx, viewport| {
        let id = viewport.ids.this;
        let mut info = egui::ViewportInfo::default();
        if CLOSE.get() == Some(id) {
            info.events.push(egui::ViewportEvent::Close);
            CLOSE.set(None);
        }
        let input = egui::RawInput {
            viewport_id: id,
            viewports: [(id, info)].into_iter().collect(),
            ..Default::default()
        };
        let mut contents = viewport.viewport_ui_cb;
        ctx.run_ui(input, |ui| contents(ui))
            .drop_without_applying_deltas();
    });
    for floating in [false, true] {
        let graph = Pane::Extension(SIGNAL_GRAPH.into());
        let mut harness = Harness::with_extensions(&[SIGNAL_GRAPH.into()]);
        harness.ctx.set_embed_viewports(false);
        let layout = &mut harness.editor.layout;
        layout.dock(graph.clone());
        let tile = layout.tree.tiles.find_pane(&graph).unwrap();
        let expected_viewport = if floating {
            layout.float(tile);
            graph.viewport()
        } else {
            layout.dock(Pane::Extension(crate::extension::SPECTRUM.into()));
            assert!(!layout.tree.active_tiles().contains(&tile));
            egui::ViewportId::ROOT
        };
        layout.open_effect_comparisons();
        let comparison = layout.floating.last().unwrap().id;
        harness.settle(DEFAULT);
        harness.commands.clear();
        CLOSE.set(Some(comparison));
        harness.frame(DEFAULT, vec![]);
        assert!(CLOSE.get().is_none());
        let layout = &harness.editor.layout;
        assert!(!layout.floating.iter().any(|window| window.id == comparison));
        assert!(
            layout
                .extension_instances()
                .iter()
                .all(|(_, id)| *id != Some(EFFECT_DIFF_INSTANCE))
        );
        let tree = if floating {
            &layout.floating[0].tree
        } else {
            &layout.tree
        };
        assert!(
            tree.active_tiles()
                .contains(&tree.tiles.find_pane(&graph).unwrap())
        );
        assert!(
            harness
                .commands
                .contains(&(expected_viewport, egui::ViewportCommand::Focus))
        );
    }
}

#[test]
fn closing_optional_extensions_stays_closed_in_the_saved_layout() {
    check_closing_and_reopening(SIGNAL_GRAPH, "signal-graph");
    #[cfg(windows)]
    check_closing_and_reopening(MASCOT, "mascot");
}

fn check_closing_and_reopening(view: &str, instance: &str) {
    let enabled = [view.to_owned()];
    let pane = Pane::Extension(view.into());
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.layout.dock(pane.clone());
    harness.editor.layout.open_extension(view, instance, false);
    harness.settle(DEFAULT);
    assert!(harness.editor.layout.has_extension_pane(view));
    let tab = harness.text(crate::extension::title(view)).unwrap();
    // egui_tiles places the 12px close button 4px after the tab title.
    harness.click(tab.right_center() + vec2(10.0, 0.0), PointerButton::Primary);
    assert!(!harness.in_tree(&pane));
    assert!(!harness.editor.layout.has_extension_pane(view));

    let text = saved::write(&harness.editor.layout);
    let mut restored = saved::read(&text, &enabled).unwrap();
    assert!(restored.extension_instances().is_empty());
    restored.open_extension(view, instance, false);
    let reopened = saved::read(&saved::write(&restored), &enabled).unwrap();
    assert_eq!(
        reopened.extension_instances(),
        HashSet::from([(view, Some(instance))])
    );
}

#[test]
fn panes_opened_by_one_cell_stack_beside_the_editor() {
    use crate::extension::{PATTERN_LIST, SONG, SPECTRUM, STEP_SEQUENCER};
    let views = [PATTERN_LIST, SONG, STEP_SEQUENCER, SPECTRUM].map(String::from);
    let opened = [
        (SONG, "song"),
        (PATTERN_LIST, "patterns"),
        (STEP_SEQUENCER, "steps"),
    ];
    let pane = |view: &str, instance: &str| Pane::ExtensionInstance {
        name: view.into(),
        id: instance.into(),
    };
    script_ui::enable(true);
    script_ui::set_enabled_extensions(&views);
    let open = |layout: &mut Layout, panes: &[(&str, &str)]| {
        for (view, instance) in panes {
            script_ui::dispatch(
                "ui.openExtension",
                &json!({"view": view, "instance": instance}),
            )
            .unwrap();
        }
        layout.open_requested_extensions();
    };
    let shown = |layout: &Layout, pane: &Pane| {
        let tile = layout.tree.tiles.find_pane(pane).unwrap();
        layout.tree.active_tiles().contains(&tile)
    };
    // The tabs of each pane, in the order of the column they are in.
    let column = |layout: &Layout, panes: &[(&str, &str)]| {
        let tiles = &layout.tree.tiles;
        let tabs: Vec<_> = (panes.iter())
            .map(|(view, instance)| {
                tiles
                    .parent_of(tiles.find_pane(&pane(view, instance)).unwrap())
                    .unwrap()
            })
            .collect();
        let parent = tiles.parent_of(tabs[0]).unwrap();
        match tiles.get(parent) {
            Some(Tile::Container(Container::Linear(linear))) => {
                assert_eq!(linear.dir, egui_tiles::LinearDir::Vertical);
                assert_eq!(linear.children, tabs);
            }
            _ => panic!("the panes are not in a column"),
        }
        parent
    };

    let mut layout = super::super::initial(&views);
    layout.area = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        vec2(1200.0, 800.0),
    ));
    open(&mut layout, &opened);
    assert!(shown(&layout, &Pane::Editor));
    for (view, instance) in opened {
        assert!(
            shown(&layout, &pane(view, instance)),
            "{view} is behind a tab"
        );
    }
    let stacked = column(&layout, &opened);
    match layout.tree.tiles.get(layout.tree.root.unwrap()) {
        Some(Tile::Container(Container::Linear(row))) => {
            assert_eq!(row.dir, egui_tiles::LinearDir::Horizontal);
            assert_eq!(
                row.children[1], stacked,
                "the column is not right of the editor"
            );
        }
        _ => panic!("the editor and the column are not side by side"),
    }

    // A later cell's pane gets a place of its own too.
    open(&mut layout, &[(SPECTRUM, "later")]);
    assert!(shown(&layout, &pane(SPECTRUM, "later")));
    assert!(shown(&layout, &Pane::Editor));

    let mut layout = super::super::initial(&views);
    layout.close_all_panes();
    open(&mut layout, &opened);
    assert_eq!(layout.tree.root, Some(column(&layout, &opened)));
    script_ui::enable(false);
}
