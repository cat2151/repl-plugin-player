use super::super::harness::{keyboard, with_keyboard, write_every_pane};
use super::*;
use eframe::egui;

fn directory(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("rpp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    directory
}

/// Lets the next poll run without waiting.
fn poll(file: &mut LayoutFile, layout: &mut Layout) {
    file.last -= POLL;
    file.poll(layout);
    file.save(layout);
}

#[test]
fn the_file_is_written_read_back_and_kept_while_broken() {
    let path = directory("layout-file").join("layout-auto.toml");
    write_every_pane(path.parent().unwrap(), &with_keyboard());
    let (mut file, mut layout) = LayoutFile::open(path.parent().unwrap(), true, &with_keyboard());
    assert!(layout.floating.is_empty());
    poll(&mut file, &mut layout);
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains("view = \"console\""), "{written}");

    // An edit is applied; a moved window is written.
    let floated = written.replace(
        "{ height = 126, view = \"builtin/keyboard\" },
",
        "",
    ) + "
[[window]]
view = \"builtin/keyboard\"
";
    std::fs::write(&path, floated).unwrap();
    poll(&mut file, &mut layout);
    assert!(file.error.is_empty(), "{}", file.error);
    assert_eq!(layout.floating_panes(), [keyboard()]);
    assert!(layout.tree.tiles.find_pane(&Pane::Console).is_some());
    let moved = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(300.0, 100.0));
    layout.seen.insert(keyboard().viewport(), moved);
    poll(&mut file, &mut layout);
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(
        written.contains("x = 10\ny = 20\nwidth = 300\nheight = 100"),
        "{written}"
    );

    // A broken edit keeps the layout and the user's text.
    std::fs::write(&path, "[root\n").unwrap();
    poll(&mut file, &mut layout);
    assert!(!file.error.is_empty());
    assert_eq!(layout.floating_panes(), [keyboard()]);
    layout.seen.clear();
    poll(&mut file, &mut layout);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "[root\n");

    // Reopened, the fixed text is the layout.
    std::fs::write(&path, written).unwrap();
    let (file, layout) = LayoutFile::open(path.parent().unwrap(), true, &with_keyboard());
    assert!(file.error.is_empty(), "{}", file.error);
    assert_eq!(layout.placed[&keyboard().viewport()], moved);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn normal_exit_archives_the_manual_layout_once() {
    let directory = directory("layout-exit");
    write_every_pane(&directory, &[]);
    let (mut file, layout) = LayoutFile::open(&directory, false, &[]);
    file.finish(&layout).unwrap();
    assert!(!file.history_directory().exists());

    let (mut file, mut layout) = LayoutFile::open(&directory, true, &[]);
    layout.main.position = Some([120.0, 100.0]);
    file.finish(&layout).unwrap();
    layout.folded_tabs.insert(vec![Pane::Editor]);
    file.finish(&layout).unwrap();
    let (mut file, layout) = LayoutFile::open(&directory, true, &[]);
    assert_eq!(layout.main.position, Some([120.0, 100.0]));
    assert_eq!(layout.folded_tabs, [vec![Pane::Editor]].into());
    file.finish(&layout).unwrap();
    let history = super::super::history::entries(&file.history_directory()).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(
        std::fs::read_to_string(&history[0].path).unwrap(),
        file::write(&layout)
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn fold_restoration_belongs_to_auto_and_requires_the_same_tab_members() {
    let directory = directory("layout-folds");
    write_every_pane(&directory, &[]);
    let (mut file, mut layout) = LayoutFile::open(&directory, true, &[]);
    layout.folded_tabs.insert(vec![Pane::Editor]);
    file.switch(&mut layout);
    assert!(layout.folded_tabs.is_empty());
    layout.folded_tabs.insert(vec![Pane::Console]);
    file.switch(&mut layout);
    assert_eq!(layout.folded_tabs, [vec![Pane::Editor]].into());
    let expected = file::write(&layout);

    let path = directory.join("layout-auto.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("folded_tabs ="));
    let changed = text
        .replace(
            "view = \"editor\" },",
            "tabs = [{ view = \"editor\" }, { view = \"console\" }] },",
        )
        .replace("{ height = 98, view = \"console\" },", "");
    assert_ne!(changed, text);
    std::fs::write(&path, changed).unwrap();
    assert!(file.read(&mut layout), "{}", file.error);
    assert!(layout.folded_tabs.is_empty());

    let config_text = text.replace("[root]", "[layout.root]");
    std::fs::write(
        directory.join("config.toml"),
        format!("[layout]\n{config_text}"),
    )
    .unwrap();
    let (config, scripted) = LayoutFile::open(&directory, false, &[]);
    assert!(config.error.is_empty(), "{}", config.error);
    assert!(scripted.folded_tabs.is_empty());
    assert_eq!(file::write(&scripted), expected);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn config_layout_is_read_and_never_written_and_switching_keeps_both() {
    let directory = directory("layout-config");
    std::fs::create_dir_all(&directory).unwrap();
    let config = directory.join("config.toml");
    let text = "# mine\n[window]\nwidth = 900\n\n[layout.root]\nrow = [{ view = \"log\" }, { view = \"editor\" }]\n";
    std::fs::write(&config, text).unwrap();
    let (mut file, mut layout) = LayoutFile::open(&directory, false, &with_keyboard());
    assert!(file.error.is_empty(), "{}", file.error);
    layout.float(layout.tree.tiles.find_pane(&Pane::Log).unwrap());
    poll(&mut file, &mut layout);
    file.save(&layout);
    assert_eq!(std::fs::read_to_string(&config).unwrap(), text);
    assert!(!directory.join("layout-auto.toml").exists());

    // An edit of the file is still applied.
    std::fs::write(&config, "[[layout.window]]\nview = \"scope\"\n").unwrap();
    poll(&mut file, &mut layout);
    assert!(file.error.is_empty(), "{}", file.error);
    assert_eq!(layout.floating_panes(), [Pane::Scope]);

    // To auto: no file yet, so the first layout, which is then written; back to the
    // config's layout; to auto again: the written layout.
    file.switch(&mut layout);
    assert!(layout.floating.is_empty());
    let auto = directory.join("layout-auto.toml");
    layout.float(layout.tree.tiles.find_pane(&Pane::Editor).unwrap());
    file.switch(&mut layout);
    assert_eq!(layout.floating_panes(), [Pane::Scope]);
    assert!(std::fs::read_to_string(&auto).unwrap().contains(
        "[[window]]
view = \"editor\""
    ));
    file.switch(&mut layout);
    assert_eq!(layout.floating_panes(), [Pane::Editor]);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn switching_takes_every_window_place_from_the_new_source_only() {
    let directory = directory("layout-switch");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("config.toml"),
        "[window]\nx = 50\ny = 60\nwidth = 900\nheight = 700\n\n[[layout.window]]\nview = \"scope\"\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("layout-auto.toml"),
        "[main]\nx = 300\ny = 200\nwidth = 1100\nheight = 650\n\n\
         [[window]]\nview = \"scope\"\nx = 900\ny = 400\nwidth = 500\nheight = 250\n",
    )
    .unwrap();
    let (mut file, mut layout) = LayoutFile::open(&directory, true, &with_keyboard());
    assert!(file.error.is_empty(), "{}", file.error);
    assert_eq!(layout.main.position, Some([300.0, 200.0]));
    let scope = Pane::Scope.viewport();
    // Where the user moved things while auto-saving.
    let main = egui::Rect::from_min_size(egui::pos2(310.0, 210.0), egui::vec2(1000.0, 600.0));
    layout.seen.insert(egui::ViewportId::ROOT, main);
    let moved = egui::Rect::from_min_size(egui::pos2(950.0, 450.0), egui::vec2(400.0, 200.0));
    layout.seen.insert(scope, moved);

    file.switch(&mut layout);
    assert!(layout.switched);
    assert_eq!(layout.main.position, Some([50.0, 60.0]));
    assert_eq!(layout.main.size, [900.0, 700.0]);
    assert!(layout.seen.is_empty() && layout.placed.is_empty());
    let auto = std::fs::read_to_string(directory.join("layout-auto.toml")).unwrap();
    assert!(
        auto.contains("[main]\nx = 310\ny = 210\nwidth = 1000\nheight = 600"),
        "{auto}"
    );

    layout.switched = false;
    file.switch(&mut layout);
    assert!(layout.switched);
    assert_eq!(layout.main.position, Some([310.0, 210.0]));
    assert_eq!(layout.main.size, [1000.0, 600.0]);
    assert_eq!(layout.placed[&scope], moved);
    std::fs::remove_dir_all(&directory).unwrap();
}

/// The `[layout]` the author has in `config.toml`, read with keyboard off.
#[test]
fn the_config_layout_reads_with_keyboard_off() {
    let directory = directory("layout-config-off");
    std::fs::create_dir_all(&directory).unwrap();
    let text =
        "[[layout.window]]\ncolumn = [{ view = \"builtin/keyboard\" }, { view = \"scope\" }]\n";
    std::fs::write(directory.join("config.toml"), text).unwrap();
    let (file, layout) = LayoutFile::open(&directory, false, &[]);
    assert!(file.error.is_empty(), "{}", file.error);
    assert_eq!(layout.floating_panes(), [Pane::Scope]);
    assert!(layout.tree.tiles.find_pane(&keyboard()).is_none());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn named_extension_is_saved_only_in_the_manual_layout() {
    let directory = directory("layout-open-extension");
    std::fs::create_dir_all(&directory).unwrap();
    let config = directory.join("config.toml");
    let text = "[[layout.window]]\nview = \"builtin/keyboard\"\n";
    std::fs::write(&config, text).unwrap();
    let enabled = with_keyboard();
    let (mut file, mut layout) = LayoutFile::open(&directory, false, &enabled);
    crate::script_ui::set_enabled_extensions(&enabled);
    crate::script_ui::enable(true);
    let open = || {
        crate::script_ui::dispatch(
            "ui.openExtension",
            &serde_json::json!({"view":"builtin/keyboard", "instance":"second"}),
        )
        .unwrap();
    };
    let instance = Pane::ExtensionInstance {
        name: "builtin/keyboard".into(),
        id: "second".into(),
    };

    open();
    assert!(layout.open_requested_extensions().is_empty());
    assert_eq!(layout.floating_panes(), [keyboard(), instance.clone()]);
    poll(&mut file, &mut layout);
    assert_eq!(std::fs::read_to_string(&config).unwrap(), text);
    assert!(!directory.join("layout-auto.toml").exists());

    file.switch(&mut layout);
    assert!(layout.tree.tiles.find_pane(&instance).is_none());
    open();
    open();
    assert!(layout.open_requested_extensions().is_empty());
    assert!(layout.tree.tiles.find_pane(&instance).is_some());
    poll(&mut file, &mut layout);
    file.switch(&mut layout);
    assert_eq!(layout.floating_panes(), [keyboard()]);
    let (file, restored) = LayoutFile::open(&directory, true, &enabled);
    assert!(file.error.is_empty(), "{}", file.error);
    assert!(restored.tree.tiles.find_pane(&instance).is_some());
    crate::script_ui::enable(false);
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_kept_layout_held_by_another_process_for_a_moment_is_still_pinned() {
    use super::super::history;
    use std::os::windows::fs::OpenOptionsExt;
    let directory = directory("layout-history-held");
    history::save(&directory, &Layout::default()).unwrap();
    let entry = history::entries(&directory).unwrap().remove(0);
    // Shared for reading and writing, not for deleting.
    let held = (std::fs::OpenOptions::new().read(true).share_mode(3))
        .open(&entry.path)
        .unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(held);
    });
    let pinned = history::set_pinned(&directory, &entry, true);
    release.join().unwrap();
    pinned.unwrap();
    assert!(history::entries(&directory).unwrap()[0].pinned());
    std::fs::remove_dir_all(&directory).unwrap();
}
