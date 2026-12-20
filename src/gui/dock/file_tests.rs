use super::super::harness::{every_pane, keyboard, with_keyboard};
use super::*;
use egui_tiles::{Container, Tile};

fn read(text: &str) -> Result<Layout, String> {
    super::read(text, &with_keyboard())
}

fn panes(layout: &Layout) -> Vec<Pane> {
    let mut panes: Vec<_> = (layout.tree.tiles.iter())
        .filter_map(|(_, tile)| match tile {
            Tile::Pane(pane) => Some(pane.clone()),
            _ => None,
        })
        .collect();
    panes.sort_by_key(|pane| format!("{pane:?}"));
    panes
}

#[test]
fn every_pane_reads_back_as_written() {
    let first = every_pane(&with_keyboard());
    let text = write(&first);
    println!("{text}");
    let read = read(&text).unwrap();
    assert_eq!(write(&read), text);
    assert!(read.floating.is_empty());
    assert_eq!(panes(&read), panes(&first));
}

#[test]
fn a_layout_with_every_pane_closed_reads_back_as_the_editor_alone() {
    let mut layout = every_pane(&with_keyboard());
    layout.close_all_panes();
    let read = read(&write(&layout)).unwrap();
    assert!(read.floating.is_empty());
    assert_eq!(panes(&read), [Pane::Editor]);
}

#[test]
fn tabs_shares_and_window_places_are_kept() {
    let text = r#"
[root]
row = [
  { width = 2, view = "editor" },
  { width = 1, column = [
    { height = 3, tabs = [{ view = "main" }, { active = true, view = "log" }] },
    { height = 1, view = "scope" },
  ] },
]

[[window]]
view = "console"
x = -1200
y = 40
width = 500
height = 180

[[window]]
view = "builtin/keyboard"
"#;
    let layout = read(text).unwrap();
    assert_eq!(layout.floating_panes(), [Pane::Console, keyboard()]);
    let console = layout.placed[&Pane::Console.viewport()];
    assert_eq!((console.min.x, console.min.y), (-1200.0, 40.0));
    assert_eq!(console.size(), egui::vec2(500.0, 180.0));
    let tiles = &layout.tree.tiles;
    let log = tiles.find_pane(&Pane::Log).unwrap();
    let Some(Tile::Container(Container::Tabs(tabs))) = tiles.get(tiles.parent_of(log).unwrap())
    else {
        panic!("log is not in tabs");
    };
    assert_eq!(tabs.active, Some(log));
    assert!(
        tiles.find_pane(&Pane::Reference).is_none(),
        "left out, stays closed"
    );
    let again = write(&layout);
    println!("{again}");
    assert_eq!(write(&read(&again).unwrap()), again);
    assert!(again.contains("width = 2, view = \"editor\""));
    assert!(again.contains("active = true, view = \"log\""));
}

#[test]
fn wrong_text_is_refused() {
    for text in [
        "[root\n",
        "[root]\nview = \"nothing\"\n",
        "[root]\nrow = [{ view = \"main\" }, { view = \"main\" }]\n",
        "[root]\nrow = [{ view = \"main\", tabs = [] }]\n",
        "[root]\ncolumn = [{ width = 1, view = \"main\" }]\n",
        "[[window]]\nview = \"console\"\nx = 1\n",
        "[[window]]\nview = \"console\"\nx = 1\ny = 1\nwidth = 0\nheight = 1\n",
        "[panes]\n",
        "[[window]]\nrow = []\n",
        "[[window]]\nview = \"console\"\nactive = true\n",
        "[[window]]\nview = \"console\"\nx = 1\ny = 1\nwidth = 1\nheight = 1\n\
         [window.monitor_placement]\nmonitor = 1\nleft_percent = 0\ntop_percent = 0\n\
         width_percent = 100\nheight_percent = 100\n",
        "[[window]]\nview = \"console\"\n[window.monitor_placement]\nmonitor = 1\n",
        "[root]\nview = \"main\"\nmonitor_placement = 1\n",
        "[main]\nx = 1\ny = 1\n",
        "[main]\nx = 1\ny = 1\nwidth = 1\nheight = 1\nview = \"main\"\n",
        "main = 1\n",
    ] {
        assert!(read(text).is_err(), "{text}");
    }
}

#[test]
fn named_extension_instances_round_trip_without_an_extra_default_pane() {
    let enabled = ["builtin/scope".to_owned()];
    let text = r#"
[root]
row = [
  { view = "builtin/scope", instance = "first" },
  { view = "builtin/scope", instance = "second" },
]

[[window]]
view = "builtin/scope"
instance = "outside"
"#;
    let layout = super::read(text, &enabled).unwrap();
    let instances = layout.extension_instances();
    assert_eq!(
        instances,
        [
            ("builtin/scope", Some("first")),
            ("builtin/scope", Some("second")),
            ("builtin/scope", Some("outside"))
        ]
        .into()
    );
    let persisted = write(&layout);
    assert!(persisted.contains("view = \"builtin/scope\"\ninstance = \"outside\""));
    assert_eq!(
        super::read(&persisted, &enabled)
            .unwrap()
            .extension_instances(),
        instances,
    );
    assert!(super::read(&text.replace("second", "first"), &enabled).is_err());
    assert!(
        super::read(text, &[])
            .unwrap()
            .extension_instances()
            .is_empty()
    );
}

#[test]
fn a_monitor_placement_is_kept_over_where_the_window_was_drawn() {
    let text = r#"
[[window]]
view = "scope"
[window.monitor_placement]
monitor = "right"
left_percent = 0
top_percent = 0
width_percent = 100
height_percent = 100
"#;
    let mut layout = read(text).unwrap();
    let id = Pane::Scope.viewport();
    assert_eq!(
        layout.monitor[&id].monitor,
        super::super::monitor::Monitor::Position(super::super::monitor::Position::Right)
    );
    assert!(!layout.placed.contains_key(&id));
    let moved = egui::Rect::from_min_size(egui::pos2(5.0, 6.0), egui::vec2(300.0, 200.0));
    layout.seen.insert(id, moved);
    let again = write(&layout);
    println!("{again}");
    assert!(
        again.contains("monitor = \"right\"") && !again.contains("x = "),
        "{again}"
    );
    assert_eq!(write(&read(&again).unwrap()), again);
}

#[test]
fn script_windows_are_not_written() {
    let mut layout = every_pane(&with_keyboard());
    layout
        .floating
        .push(Float::single(Pane::Script("w".into())));
    layout.dock(Pane::Script("tab".into()));
    let text = write(&layout);
    assert!(!text.contains("\"w\"") && !text.contains("tab\""), "{text}");
    assert!(read(&text).is_ok());
}

#[test]
fn a_window_tree_is_kept_and_named_by_its_first_view() {
    let text = r#"
[[window]]
row = [
  { width = 2, tabs = [{ view = "scope" }, { active = true, view = "log" }] },
  { width = 1, view = "builtin/keyboard" },
]
x = 10
y = 20
width = 700
height = 400
"#;
    let layout = read(text).unwrap();
    assert_eq!(
        layout.floating_panes(),
        [Pane::Scope, Pane::Log, keyboard()]
    );
    let id = layout.floating[0].id;
    assert_eq!(id, Pane::Scope.viewport());
    assert_eq!(layout.placed[&id].size(), egui::vec2(700.0, 400.0));
    assert!(layout.tree.tiles.find_pane(&Pane::Log).is_none());
    let again = write(&layout);
    println!("{again}");
    assert!(again.contains("active = true, view = \"log\""), "{again}");
    assert!(
        again.contains("width = 1, view = \"builtin/keyboard\""),
        "{again}"
    );
    assert_eq!(write(&read(&again).unwrap()), again);
}

#[test]
fn the_view_line_names_the_enabled_extensions() {
    let text = write(&super::super::initial(&with_keyboard()));
    let line = text.lines().next().unwrap();
    assert!(line.contains("keyboard"), "{line}");
    let text = write(&super::super::initial(&[]));
    let line = text.lines().next().unwrap();
    assert!(!line.contains("keyboard"), "{line}");
}

/// The author's layout keeps reading after keyboard is turned off in `config.toml`.
#[test]
fn a_disabled_extension_is_left_out_and_its_emptied_window_with_it() {
    let text = "[[window]]\ncolumn = [{ view = \"builtin/keyboard\" }, { view = \"scope\" }]\n\
                [[window]]\ntabs = [{ view = \"builtin/keyboard\" }]\nx = 0\ny = 0\nwidth = 600\nheight = 500\n";
    let layout = super::read(text, &[]).unwrap();
    assert_eq!(layout.floating_panes(), [Pane::Scope]);
    assert!(!panes(&layout).contains(&keyboard()));
    let again = write(&layout);
    println!("{again}");
    assert!(!again.contains("keyboard"), "{again}");
}

#[test]
fn an_unknown_view_is_refused_with_or_without_extensions() {
    for extensions in [vec![], with_keyboard()] {
        let Err(error) = super::read(
            "[root]
view = \"nothing\"
",
            &extensions,
        ) else {
            panic!("an unknown view is read");
        };
        assert!(error.contains("nothing"), "{error}");
    }
}
