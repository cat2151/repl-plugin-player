use super::super::harness::{DEFAULT, Harness};
use super::super::persist::LayoutFile;
use super::super::{collapse::saved, file};
use super::*;
use eframe::egui::{self, Pos2, pos2, vec2};
use std::cell::RefCell;

const ID: &str = "Pads";

fn surface(id: &str) -> Pane {
    Pane::Surface(id.into())
}

fn show(harness: &mut Harness, id: &str) {
    let definition = serde_json::json!({"definition": {
        "id": id, "width": 400, "height": 300,
        "regions": [{"rect": [0, 0, 400, 300], "color": [40, 50, 60]}]
    }});
    crate::script_ui::dispatch("ui.surface.show", &definition).unwrap();
    harness.settle(DEFAULT);
}

fn close(harness: &mut Harness, id: &str) {
    crate::script_ui::dispatch("ui.close", &serde_json::json!({"id": id})).unwrap();
    harness.settle(DEFAULT);
}

fn harness(layout: Layout) -> Harness {
    crate::script_ui::enable(true);
    let mut harness = Harness::new();
    harness.editor.layout = layout;
    harness
}

/// Another run of the app: the layout as the file has it.
fn reopened(old: &Harness) -> Harness {
    let text = saved::write(&old.editor.layout);
    println!("{text}");
    crate::script_ui::enable(true);
    let mut next = harness(saved::read(&text, &[]).unwrap());
    next.settle(DEFAULT);
    assert!(panes(&next).iter().all(|(pane, _)| !pane.is_transient()));
    assert!(next.editor.layout.floating.is_empty());
    next
}

/// The panes of the main tree with their places; a hidden tab has none.
fn panes(harness: &Harness) -> Vec<(Pane, Option<Rect>)> {
    let tiles = &harness.editor.layout.tree.tiles;
    let mut panes: Vec<_> = (tiles.iter())
        .filter_map(|(&id, tile)| match tile {
            Tile::Pane(pane) => {
                Some((pane.clone(), tiles.rect(id).filter(|_| active(harness, id))))
            }
            Tile::Container(_) => None,
        })
        .collect();
    panes.sort_by(|a, b| a.0.cmp(&b.0));
    panes
}

fn active(harness: &Harness, tile: TileId) -> bool {
    harness.editor.layout.tree.active_tiles().contains(&tile)
}

fn rect(harness: &Harness, pane: &Pane) -> Rect {
    let found = panes(harness).into_iter().find(|(other, _)| other == pane);
    found
        .and_then(|(_, rect)| rect)
        .unwrap_or_else(|| panic!("{pane:?} is not shown"))
}

fn assert_near(after: Rect, before: Rect, what: &str) {
    let off = (after.min - before.min)
        .abs()
        .max((after.max - before.max).abs());
    assert!(off.max_elem() <= 2.0, "{what}: {before:?} -> {after:?}");
}

/// The layout `text` with the surface in the place of its console.
fn with_surface(text: &str) -> Layout {
    let mut layout = file::read(text, &[]).unwrap();
    let console = layout.tree.tiles.find_pane(&Pane::Console).unwrap();
    layout.tree.tiles.insert(console, Tile::Pane(surface(ID)));
    layout
}

#[test]
fn a_surface_docked_at_the_right_edge_and_resized_comes_back_after_a_restart() {
    let directory = std::env::temp_dir().join(format!("rpp-surface-place-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("layout-auto.toml"),
        "[root]\nrow = [{ width = 1.2, view = \"editor\" }, { width = 0.8, column = [{ view = \"timeline\" }, { view = \"log\" }] }]\n",
    )
    .unwrap();
    let (mut source, layout) = LayoutFile::open(&directory, true, &[]);
    let mut first = harness(layout);
    first.settle(DEFAULT);
    show(&mut first, ID);
    first.dock().unwrap();
    let tab = first.text(ID).unwrap().center();
    first.drag(tab, pos2(DEFAULT.x - 4.0, DEFAULT.y / 2.0));
    let dropped = rect(&first, &surface(ID));
    let border = pos2(dropped.left() - 0.5, DEFAULT.y / 2.0);
    first.drag(border, border - vec2(137.0, 0.0));
    let before = rect(&first, &surface(ID));
    println!("dropped at {dropped:?}, resized to {before:?}");
    assert!(before.left() > rect(&first, &Pane::Timeline).right());
    assert!((before.width() - dropped.width() - 137.0).abs() < 8.0);

    let tab = first.text(ID).unwrap();
    first.click(
        pos2(tab.right() + 10.0, tab.center().y),
        egui::PointerButton::Primary,
    );
    assert!(!first.in_tree(&surface(ID)) && surface_ids().is_empty());
    source.finish(&first.editor.layout).unwrap();

    let (source, layout) = LayoutFile::open(&directory, true, &[]);
    assert!(source.error.is_empty(), "{}", source.error);
    let mut second = harness(layout);
    second.settle(DEFAULT);
    assert!(!second.in_tree(&surface(ID)));
    show(&mut second, ID);
    assert_near(rect(&second, &surface(ID)), before, "the surface");
    crate::script_ui::enable(false);
    std::fs::remove_dir_all(&directory).unwrap();
}

fn surface_ids() -> Vec<String> {
    crate::script_ui::surface::ids()
}

#[test]
fn every_kind_of_split_and_tabs_is_made_again_with_the_panes_around_it() {
    let places = [
        // Beside one pane, on each side.
        "row = [{ width = 0.7, view = 'editor' }, { width = 1.3, view = 'console' }]",
        "row = [{ width = 0.7, view = 'console' }, { width = 1.3, view = 'editor' }]",
        "column = [{ height = 1.6, view = 'editor' }, { height = 0.4, view = 'console' }]",
        // Between others.
        "row = [{ width = 0.7, view = 'editor' }, { width = 0.61, view = 'console' }, { width = 1.7, view = 'log' }]",
        // Below a row that egui_tiles merges into the outer one without the surface.
        "row = [{ width = 1.31, column = [{ height = 1.3, row = [{ width = 0.6, view = 'editor' }, { width = 1.4, view = 'log' }] }, { height = 0.7, view = 'console' }] }, { width = 0.69, view = 'timeline' }]",
        "row = [{ width = 0.4, view = 'timeline' }, { width = 1.6, column = [{ height = 0.5, view = 'console' }, { height = 1.5, row = [{ view = 'editor' }, { view = 'log' }] }] }]",
        // Beside a column, and in one inside a row.
        "row = [{ width = 1.2, column = [{ view = 'editor' }, { view = 'log' }] }, { width = 0.8, view = 'console' }]",
        "row = [{ view = 'editor' }, { width = 0.8, column = [{ height = 0.3, view = 'log' }, { height = 1.1, view = 'console' }] }]",
        // Tabs.
        "row = [{ view = 'editor' }, { tabs = [{ view = 'log' }, { active = true, view = 'console' }, { view = 'timeline' }] }]",
    ];
    for place in places {
        let text = format!("[root]\n{place}\n");
        let mut first = harness(Layout::default());
        show(&mut first, ID);
        first.editor.layout = with_surface(&text);
        first.settle(DEFAULT);
        let before = panes(&first);
        assert!(before.contains(&(surface(ID), Some(rect(&first, &surface(ID))))));
        close(&mut first, ID);

        // In the same run, and after a restart.
        let second = reopened(&first);
        for mut harness in [first, second] {
            assert!(!harness.in_tree(&surface(ID)));
            show(&mut harness, ID);
            let after = panes(&harness);
            assert_eq!(after.len(), before.len());
            for ((pane, after), (_, before)) in after.iter().zip(&before) {
                assert_eq!(after.is_some(), before.is_some(), "{place}: {pane:?}");
                if let (Some(after), Some(before)) = (after, before) {
                    assert_near(*after, *before, &format!("{place}: {pane:?}"));
                }
            }
            close(&mut harness, ID);
        }
    }
    crate::script_ui::enable(false);
}

#[test]
fn a_changed_layout_keeps_the_surface_beside_a_pane_that_is_left_or_in_the_tabs() {
    let mut first = harness(Layout::default());
    show(&mut first, ID);
    first.editor.layout = with_surface(
        "[root]\nrow = [{ view = 'editor' }, { view = 'log' }, { width = 1.0, view = 'console' }]\n",
    );
    first.settle(DEFAULT);
    close(&mut first, ID);
    let places = first.editor.layout.surfaces.clone();
    let open = |root: &str| {
        let mut layout = file::read(&format!("[root]\n{root}\n"), &[]).unwrap();
        layout.surfaces = places.clone();
        let mut harness = harness(layout);
        show(&mut harness, ID);
        harness
    };
    // The log is gone: right of the editor, at a third of the width.
    let beside = open("view = 'editor'");
    let (editor, pads) = (rect(&beside, &Pane::Editor), rect(&beside, &surface(ID)));
    assert!(editor.right() < pads.left());
    assert!((pads.width() - DEFAULT.x / 3.0).abs() < 4.0, "{pads:?}");
    // A pane the split did not have keeps its place.
    let between = open("column = [{ view = 'editor' }, { view = 'timeline' }]");
    let timeline = rect(&between, &Pane::Timeline);
    assert!((timeline.width() - DEFAULT.x).abs() < 2.0, "{timeline:?}");
    assert!(rect(&between, &surface(ID)).bottom() < timeline.top());
    // Neither is left: a tab that is shown.
    let tab = open("view = 'timeline'");
    assert_eq!(panes(&tab).len(), 2);
    let pads = rect(&tab, &surface(ID));
    assert!((pads.width() - DEFAULT.x).abs() < 2.0, "{pads:?}");
    crate::script_ui::enable(false);
}

thread_local! {
    /// The OS windows on the screen: where the user has them, or where they opened.
    static WINDOWS: RefCell<BTreeMap<egui::ViewportId, Rect>> = RefCell::default();
}

/// Draws OS windows as eframe does: a new one opens where its builder says.
fn real_windows(harness: &Harness) {
    harness.ctx.set_embed_viewports(false);
    WINDOWS.take();
    egui::Context::set_immediate_viewport_renderer(|ctx, viewport| {
        let id = viewport.ids.this;
        let builder = &viewport.builder;
        let asked = Rect::from_min_size(
            builder.position.unwrap_or(pos2(5.0, 5.0)),
            builder.inner_size.unwrap(),
        );
        let outer = WINDOWS.with_borrow_mut(|windows| *windows.entry(id).or_insert(asked));
        let info = egui::ViewportInfo {
            outer_rect: Some(outer),
            inner_rect: Some(outer),
            ..Default::default()
        };
        let input = egui::RawInput {
            viewport_id: id,
            viewports: std::iter::once((id, info)).collect(),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, outer.size())),
            ..Default::default()
        };
        let mut contents = viewport.viewport_ui_cb;
        let output = ctx.run_ui(input, |ui| contents(ui));
        output.drop_without_applying_deltas();
    });
}

#[test]
fn own_windows_come_back_at_their_place_by_id() {
    let mut first = harness(file::read("[root]\nview = 'editor'\n", &[]).unwrap());
    real_windows(&first);
    show(&mut first, ID);
    show(&mut first, "Other");
    let places = [
        (
            ID,
            Rect::from_min_size(pos2(310.0, 120.0), vec2(777.0, 444.0)),
        ),
        (
            "Other",
            Rect::from_min_size(pos2(-1500.0, 40.0), vec2(500.0, 600.0)),
        ),
    ];
    WINDOWS.with_borrow_mut(|windows| {
        for (id, place) in places {
            assert_ne!(windows.insert(surface(id).viewport(), place), None);
        }
    });
    first.settle(DEFAULT);
    for (id, _) in places {
        close(&mut first, id);
    }

    let second = reopened(&first);
    for mut harness in [first, second] {
        real_windows(&harness);
        for (id, place) in places {
            show(&mut harness, id);
            let opened = WINDOWS.with_borrow(|windows| windows[&surface(id).viewport()]);
            assert_near(opened, place, id);
        }
        assert_eq!(harness.editor.layout.floating.len(), 2);
        for (id, _) in places {
            close(&mut harness, id);
        }
    }
    crate::script_ui::enable(false);
}

#[test]
fn only_the_auto_layout_saves_places_and_a_wrong_entry_is_left_out() {
    let mut first = harness(Layout::default());
    show(&mut first, ID);
    first.editor.layout =
        with_surface("[root]\nrow = [{ view = 'editor' }, { view = 'console' }]\n");
    first.settle(DEFAULT);
    let layout = &first.editor.layout;
    assert!(!file::write(layout).contains(ID));
    let text = saved::write(layout);
    let read = saved::read(&text, &[]).unwrap();
    assert_eq!(read.surfaces, layout.surfaces);
    // Copied into config.toml, the text still reads.
    assert!(file::read(&text, &[]).unwrap().surfaces.is_empty());
    let wrong = text.replace(
        &format!("{KEY} = ["),
        &format!("{KEY} = [\n3, {{ surface = 'x' }},"),
    );
    assert_ne!(wrong, text);
    assert_eq!(saved::read(&wrong, &[]).unwrap().surfaces, layout.surfaces);
    crate::script_ui::enable(false);
}
