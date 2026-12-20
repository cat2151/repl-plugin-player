use super::*;
use crate::gui::dock::{
    Float, file,
    harness::{DEFAULT, Harness},
};
use egui::{Event, Key, Modifiers, PointerButton, Rect};

fn pane_tabs(tree: &Tree<Pane>, pane: &Pane) -> (TileId, Rect) {
    let tiles = &tree.tiles;
    let tab = tiles.find_pane(pane).unwrap();
    let group = tiles.parent_of(tab).unwrap();
    (group, tiles.rect(group).unwrap())
}

fn tabs(h: &Harness, pane: &Pane) -> (TileId, Rect) {
    pane_tabs(&h.editor.layout.tree, pane)
}

fn body(h: &Harness, pane: &Pane) -> Option<Rect> {
    let tiles = &h.editor.layout.tree.tiles;
    tiles.find_pane(pane).and_then(|id| tiles.rect(id))
}

fn toggle(h: &mut Harness, pane: &Pane) {
    let at = tabs(h, pane).1.min + egui::vec2(12.0, 12.0);
    h.click(at, PointerButton::Primary);
}

fn chevron_direction(h: &Harness, pane: &Pane) -> egui::Vec2 {
    let button = tabs(h, pane).1.min + egui::vec2(12.0, 12.0);
    h.shapes()
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Path(path)
                if path.points.len() == 3
                    && path.stroke.width == 1.75
                    && path.points[1].distance(button) < 6.0 =>
            {
                let [start, tip, end] = path.points[..] else {
                    unreachable!()
                };
                Some(tip - start.lerp(end, 0.5))
            }
            _ => None,
        })
        .expect("a chevron in the pane header")
}

fn drawn_title<'a>(h: &'a Harness, title: &str) -> &'a egui::epaint::TextShape {
    h.shapes()
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == title => Some(text),
            _ => None,
        })
        .expect("the title of the folded pane")
}

fn key(h: &mut Harness, key: Key, modifiers: Modifiers) {
    h.frame(
        DEFAULT,
        vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }],
    );
    h.settle(DEFAULT);
}

fn pair(dir: egui_tiles::LinearDir) -> Harness {
    let mut h = Harness::with_extensions(&[]);
    h.editor.layout.tree = Tree::new_container(
        egui::Id::unique("fold-test"),
        match dir {
            egui_tiles::LinearDir::Horizontal => egui_tiles::ContainerKind::Horizontal,
            egui_tiles::LinearDir::Vertical => egui_tiles::ContainerKind::Vertical,
        },
        vec![Pane::Editor, Pane::Console],
    );
    h.settle(DEFAULT);
    h
}

#[test]
fn horizontal_strip_stays_on_its_side_and_releases_its_width() {
    let mut h = pair(egui_tiles::LinearDir::Horizontal);
    let left = tabs(&h, &Pane::Editor).1;
    let right = tabs(&h, &Pane::Console).1;
    assert!(chevron_direction(&h, &Pane::Editor).x < 0.0);
    assert!(chevron_direction(&h, &Pane::Console).x > 0.0);
    let layout = file::write(&h.editor.layout);
    for (folded, other, edge, title) in [
        (Pane::Editor, Pane::Console, left.left(), "JavaScript"),
        (Pane::Console, Pane::Editor, right.right(), "Console"),
    ] {
        toggle(&mut h, &folded);
        let strip = tabs(&h, &folded).1;
        assert!((strip.width() - 24.0).abs() < 0.1, "{strip:?}");
        let actual = if folded == Pane::Editor {
            strip.left()
        } else {
            strip.right()
        };
        assert!((actual - edge).abs() < 0.1);
        assert!(tabs(&h, &other).1.width() > 1000.0);
        if folded == Pane::Editor {
            assert!(chevron_direction(&h, &folded).x > 0.0);
        } else {
            assert!(chevron_direction(&h, &folded).x < 0.0);
        }
        assert_eq!(file::write(&h.editor.layout), layout);
        let title = drawn_title(&h, title);
        assert_eq!(title.angle, std::f32::consts::FRAC_PI_2);
        let bounds = title.visual_bounding_rect();
        assert!(strip.contains_rect(bounds), "{strip:?} {bounds:?}");
        assert!(bounds.top() > strip.top() + 24.0, "{bounds:?}");
        h.click(bounds.center(), PointerButton::Primary);
        assert_eq!(tabs(&h, &Pane::Editor).1, left);
        assert_eq!(tabs(&h, &Pane::Console).1, right);
    }
}

#[test]
fn a_short_side_strip_elides_the_title_within_the_strip() {
    let mut h = pair(egui_tiles::LinearDir::Horizontal);
    toggle(&mut h, &Pane::Editor);
    h.settle(egui::vec2(DEFAULT.x, 72.0));
    let title = drawn_title(&h, "JavaScript");
    assert!(title.galley.elided);
    assert!(
        tabs(&h, &Pane::Editor)
            .1
            .contains_rect(title.visual_bounding_rect())
    );
}

#[test]
fn a_folded_pane_draws_as_a_strip_after_restarting_the_editor() {
    use crate::gui::dock::persist::LayoutFile;
    use eframe::App as _;
    let directory = std::env::temp_dir().join(format!("rpp-fold-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    crate::gui::dock::harness::write_every_pane(&directory, &[]);
    let (file, layout) = LayoutFile::open(&directory, true, &[]);
    let mut first = Harness::with_extensions(&[]);
    first.editor.layout_file = Some(file);
    first.editor.layout = layout;
    first.settle(DEFAULT);
    toggle(&mut first, &Pane::Editor);
    first.editor.on_exit(None);

    let (file, layout) = LayoutFile::open(&directory, true, &[]);
    assert!(file.error.is_empty(), "{}", file.error);
    let mut next = Harness::with_extensions(&[]);
    next.editor.layout_file = Some(file);
    next.editor.layout = layout;
    next.settle(DEFAULT);
    let strip = tabs(&next, &Pane::Editor).1;
    assert!((strip.width() - 24.0).abs() < 0.1, "{strip:?}");
    let title = drawn_title(&next, "JavaScript");
    assert_eq!(title.angle, std::f32::consts::FRAC_PI_2);
    next.click(
        title.visual_bounding_rect().center(),
        PointerButton::Primary,
    );
    assert!(tabs(&next, &Pane::Editor).1.width() > 600.0);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn vertical_folding_keeps_only_the_active_title_and_restores_the_same_tab() {
    let mut h = pair(egui_tiles::LinearDir::Vertical);
    let (group, original) = tabs(&h, &Pane::Console);
    let tiles = &mut h.editor.layout.tree.tiles;
    let tab = tiles.insert_pane(Pane::Log);
    let Some(egui_tiles::Tile::Container(egui_tiles::Container::Tabs(tabs_group))) =
        tiles.get_mut(group)
    else {
        unreachable!();
    };
    tabs_group.add_child(tab);
    tabs_group.set_active(tab);
    h.settle(DEFAULT);
    assert!(chevron_direction(&h, &Pane::Log).y > 0.0);
    toggle(&mut h, &Pane::Log);
    assert!(chevron_direction(&h, &Pane::Log).x > 0.0);
    let folded = tabs(&h, &Pane::Log).1;
    assert!((folded.height() - 24.0).abs() < 0.1, "{folded:?}");
    assert!(body(&h, &Pane::Console).is_none());
    assert!(h.text("Console").is_none());
    assert!(h.text(t("m008")).is_some());
    let reopen = egui::pos2(folded.right() - 30.0, folded.center().y);
    h.click(reopen, PointerButton::Primary);
    assert_eq!(tabs(&h, &Pane::Log).1, original);
    assert!(body(&h, &Pane::Log).is_some());
    assert!(body(&h, &Pane::Console).is_none());
}

#[test]
fn shortcuts_move_focus_past_folds_and_search_can_restore_them() {
    let mut h = pair(egui_tiles::LinearDir::Vertical);
    let host = h.editor.layout.tree.id();
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    };
    key(&mut h, Key::F6, ctrl);
    assert!(h.editor.layout.folded_tabs.contains(&[Pane::Editor][..]));
    assert_eq!(
        h.editor.pane_collapse.focused.get(&host),
        Some(&Pane::Console)
    );
    key(&mut h, Key::F6, Modifiers::NONE);
    assert_eq!(
        h.editor.pane_collapse.focused.get(&host),
        Some(&Pane::Console)
    );
    key(
        &mut h,
        Key::F6,
        Modifiers {
            shift: true,
            ..ctrl
        },
    );
    h.frame(DEFAULT, vec![Event::Text("JavaScript".into())]);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(!h.editor.layout.folded_tabs.contains(&[Pane::Editor][..]));
    assert_eq!(
        h.editor.pane_collapse.focused.get(&host),
        Some(&Pane::Console)
    );
}

#[test]
fn all_folded_headers_take_only_a_line_each_and_a_lone_tab_group_stays_open() {
    let mut h = pair(egui_tiles::LinearDir::Vertical);
    toggle(&mut h, &Pane::Console);
    toggle(&mut h, &Pane::Editor);
    let console = h.text("Console").unwrap();
    assert!(console.top() < 48.0);
    h.click(
        egui::pos2(console.center().x, 500.0),
        PointerButton::Primary,
    );
    assert!(h.editor.layout.folded_tabs.contains(&[Pane::Console][..]));
    h.editor.layout.tree = Tree::new_tabs(
        egui::Id::unique("fold-test"),
        vec![Pane::Console, Pane::Editor],
    );
    h.settle(DEFAULT);
    assert!(body(&h, &Pane::Console).unwrap().height() > 700.0);
    assert!(h.text("JavaScript").is_some());
}

#[test]
fn back_to_editor_opens_its_folded_tab_group_and_places_the_caret() {
    let mut h = pair(egui_tiles::LinearDir::Horizontal);
    h.editor.startup.update(true, false);
    h.settle(DEFAULT);
    toggle(&mut h, &Pane::Editor);
    assert!(h.editor.layout.folded_tabs.contains(&[Pane::Editor][..]));
    key(&mut h, Key::Tab, Modifiers::NONE);
    assert!(!h.editor.layout.folded_tabs.contains(&[Pane::Editor][..]));
    assert_eq!(
        h.editor
            .pane_collapse
            .focused
            .get(&h.editor.layout.tree.id()),
        Some(&Pane::Editor)
    );
    assert!(
        h.ctx
            .memory(|memory| memory.has_focus(egui::Id::unique("script_text")))
    );
}

#[test]
fn a_floating_split_has_its_own_fold_controls() {
    let mut h = pair(egui_tiles::LinearDir::Vertical);
    h.editor.layout.tree = Tree::new_tabs(egui::Id::unique("fold-test"), vec![Pane::Editor]);
    let id = Pane::Main.viewport();
    let tree = Tree::new_vertical(Float::tree_id(id), vec![Pane::Main, Pane::Console]);
    h.editor.layout.floating.push(Float { id, tree });
    h.settle(DEFAULT);
    let (_, before) = pane_tabs(&h.editor.layout.floating[0].tree, &Pane::Console);
    h.click(before.min + egui::vec2(12.0, 12.0), PointerButton::Primary);
    let (_, folded) = pane_tabs(&h.editor.layout.floating[0].tree, &Pane::Console);
    assert!((folded.height() - 24.0).abs() < 0.1, "{folded:?}");
    assert!(h.editor.layout.folded_tabs.contains(&[Pane::Console][..]));
    assert!(h.text("JavaScript").is_some());
    h.click(folded.center(), PointerButton::Primary);
    assert_eq!(
        pane_tabs(&h.editor.layout.floating[0].tree, &Pane::Console).1,
        before
    );
}

#[test]
fn nested_vertical_panes_fold_along_their_immediate_split() {
    let mut h = Harness::with_extensions(&[]);
    h.settle(DEFAULT);
    let editor = tabs(&h, &Pane::Editor).1;
    let main = tabs(&h, &Pane::Main).1;
    let console = tabs(&h, &Pane::Console).1;
    toggle(&mut h, &Pane::Console);
    let strip = tabs(&h, &Pane::Console).1;
    assert_eq!(strip.x_range(), console.x_range());
    assert!((strip.height() - 24.0).abs() < 0.1);
    assert!(tabs(&h, &Pane::Main).1.height() > main.height());
    assert_eq!(tabs(&h, &Pane::Editor).1, editor);
}
