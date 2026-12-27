use super::*;
use crate::gui::{
    Editor,
    dock::harness::{DEFAULT, Harness},
    pane_inputs::Place,
    settings::Settings,
};
use crate::script_ui;
use egui::ViewportCommand;
use serde_json::Value;

#[path = "preset_flow_tests.rs"]
mod flow;

const PRESETS: &str = r#"
[[preset]]
name = "Alone"
[preset.root]
view = "editor"

[[preset]]
name = "Broken"
[preset.root]
view = "no-such-view"

[[preset]]
name = "Placed"
[preset.main]
x = 30
y = 40
width = 900
height = 500
[preset.root]
column = [{ view = "editor" }, { view = "log" }]

[[preset]]
[preset.root]
view = "editor"
"#;

const PLACED: [f32; 4] = [12.0, 8.0, 1920.0, 1057.0];

struct Case {
    directory: PathBuf,
    harness: Harness,
}

impl Case {
    /// The app with `ORIGINAL` as its layout, its main window last seen at `PLACED`.
    fn new(test: &str) -> Self {
        let directory = directory(test);
        fs::write(directory.join("layout-auto.toml"), ORIGINAL).unwrap();
        let (file, mut layout) = persist::LayoutFile::open(&directory, true, &[]);
        let status = directory.join("status.json");
        let [x, y, width, height] = PLACED;
        layout.seen.insert(
            egui::ViewportId::ROOT,
            egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, height)),
        );
        let mut harness = Harness::with_extensions(&[]);
        harness.ctx.set_embed_viewports(true);
        harness.editor.settings = Settings::new(Ok(status), Ok(directory.join("config.toml")));
        harness.editor.layout_file = Some(file);
        harness.editor.layout = layout;
        Self { directory, harness }
    }

    fn editor(&mut self) -> &mut Editor {
        &mut self.harness.editor
    }

    fn open(&mut self) {
        let presets = preset::parse(PRESETS).unwrap();
        self.editor().open_layout_picker(Some(presets)).unwrap();
    }

    fn press(&mut self, key: Key) {
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let input = RawInput {
            events: vec![event(true), event(false)],
            ..Default::default()
        };
        let editor = &mut self.harness.editor;
        (self.harness.ctx)
            .run_ui(input, |ui| editor.show_layout_preview(ui.ctx()))
            .drop_without_applying_deltas();
    }

    fn session(&mut self) -> &mut Session {
        self.editor().layout_picker.0.as_mut().unwrap()
    }

    fn labels(&mut self) -> Vec<String> {
        let ctx = self.harness.ctx.clone();
        drawn_labels(&ctx, self.session())
    }

    fn saved(&self) -> String {
        fs::read_to_string(self.directory.join("layout-auto.toml")).unwrap()
    }

    /// Draws the layout chosen last and returns what it asked of the main window.
    fn main_commands(&mut self) -> Vec<ViewportCommand> {
        self.harness.commands.clear();
        self.harness.frame(DEFAULT, vec![]);
        (self.harness.commands.drain(..))
            .filter(|(id, _)| *id == egui::ViewportId::ROOT)
            .map(|(_, command)| command)
            .filter(|command| {
                matches!(
                    command,
                    ViewportCommand::OuterPosition(_) | ViewportCommand::InnerSize(_)
                )
            })
            .collect()
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn a_preset_is_previewed_without_writing_and_escape_brings_everything_back() {
    let mut case = Case::new("preset-cancel");
    let console = Pane::Console.viewport();
    let moved = egui::Rect::from_min_size(egui::pos2(205.0, 135.0), egui::vec2(320.0, 230.0));
    let layout = &mut case.editor().layout;
    layout.seen.insert(console, moved);
    layout.folded_tabs.insert(vec![Pane::Editor]);
    let input = ("builtin/note-flow".to_owned(), None);
    let place = Place {
        track: 1,
        port: None,
        step: None,
    };
    case.editor()
        .load_input_places([(input.clone(), place)].into());

    case.open();
    case.press(Key::ArrowDown);
    assert!(case.editor().layout.floating_panes().is_empty());
    assert!(case.editor().layout.folded_tabs.is_empty());
    assert!(case.editor().clip_panes.saved.is_empty());
    assert_eq!(case.saved(), ORIGINAL);
    assert!(!case.directory.join("layouts").exists());

    case.press(Key::Escape);
    let editor = case.editor();
    assert!(!editor.layout_picker.active());
    assert_eq!(editor.layout.floating_panes(), [Pane::Console]);
    assert_eq!(editor.layout.placed[&console], moved);
    assert_eq!(editor.layout.folded_tabs, [vec![Pane::Editor]].into());
    assert_eq!(editor.clip_panes.saved.get(&input), Some(&1));
    assert_eq!(case.saved(), ORIGINAL);
    assert!(!case.directory.join("layouts").exists());
}

#[test]
fn a_confirmed_preset_is_saved_and_the_history_list_returns_to_the_layout_before_it() {
    let mut case = Case::new("preset-confirm");
    case.open();
    case.press(Key::ArrowDown);
    case.press(Key::Enter);
    assert!(!case.editor().layout_picker.active());
    let (_, saved) = persist::LayoutFile::open(&case.directory, true, &[]);
    assert!(saved.floating_panes().is_empty());
    let [x, y, width, height] = PLACED;
    assert_eq!(saved.main.position, Some([x, y]));
    assert_eq!(saved.main.size, [width, height]);
    let history = case.directory.join("layouts");
    assert_eq!(history::entries(&history).unwrap().len(), 1);

    case.editor().open_layout_preview().unwrap();
    case.press(Key::ArrowDown);
    case.press(Key::ArrowDown);
    assert_eq!(case.editor().layout.floating_panes(), [Pane::Console]);
    case.press(Key::Enter);
    let (_, saved) = persist::LayoutFile::open(&case.directory, true, &[]);
    assert_eq!(saved.floating_panes(), [Pane::Console]);
}

#[test]
fn only_a_preset_with_a_main_window_moves_it() {
    let mut case = Case::new("preset-main");
    case.main_commands();
    let [x, y, width, height] = PLACED;
    let original = [
        ViewportCommand::OuterPosition(egui::pos2(x, y)),
        ViewportCommand::InnerSize(egui::vec2(width, height)),
    ];
    case.open();
    case.press(Key::ArrowDown);
    assert_eq!(case.editor().layout.main.position, Some([x, y]));
    assert_eq!(case.editor().layout.main.size, [width, height]);
    assert_eq!(case.main_commands(), []);
    case.press(Key::ArrowUp);
    assert_eq!(case.main_commands(), []);

    for _ in 0..3 {
        case.press(Key::ArrowDown);
    }
    let placed = [
        ViewportCommand::OuterPosition(egui::pos2(30.0, 40.0)),
        ViewportCommand::InnerSize(egui::vec2(900.0, 500.0)),
    ];
    assert_eq!(case.main_commands(), placed);
    case.press(Key::Escape);
    assert_eq!(case.main_commands(), original);
}

#[test]
fn a_preset_that_does_not_read_shows_its_error_and_cannot_be_confirmed() {
    let mut case = Case::new("preset-broken");
    case.open();
    for (steps, name) in [(2, "Broken"), (2, "#4")] {
        for _ in 0..steps {
            case.press(Key::ArrowDown);
        }
        let error = case.session().error.clone().unwrap();
        assert!(error.starts_with(name), "{error}");
        case.press(Key::Enter);
        assert!(case.editor().layout_picker.active());
        assert_eq!(case.saved(), ORIGINAL);
    }
    case.press(Key::ArrowUp);
    assert_eq!(case.session().error, None);
    case.press(Key::Enter);
    assert!(!case.editor().layout_picker.active());
}

#[test]
fn the_preset_list_has_names_in_order_and_nothing_to_rename_or_pin() {
    let mut case = Case::new("preset-list");
    case.open();
    let names = [
        t("layout_history_original"),
        "Alone",
        "Broken",
        "Placed",
        "#4",
    ];
    assert_eq!(case.labels(), names);
    for _ in 0..2 {
        case.press(Key::F2);
        assert!(case.session().name_edit.is_none());
        case.press(Key::ArrowDown);
    }
}

#[test]
fn a_file_that_is_not_a_list_of_presets_is_an_error() {
    for text in [
        "[[preset]",
        "preset = 1",
        "preset = [1]",
        "[[presets]]\nname = 'a'",
    ] {
        let error = preset::parse(text).err().expect(text);
        assert!(error.starts_with("layout-presets.toml: "), "{error}");
    }
    assert!(preset::parse("").unwrap().is_empty());
    preset::load().unwrap();
}

const STEPS: &str = r#"
[[preset]]
name = "Steps"
[preset.root]
row = [
    { view = "editor" },
    { column = [
        { view = "builtin/keyboard" },
        { tabs = [{ view = "builtin/step-sequencer", instance = "steps" }] },
    ] },
]

[[preset]]
name = "No such DLL"
[preset.root]
view = "no-such-dll/pane"
"#;

#[test]
fn a_preset_turns_on_the_extensions_it_needs_once_it_is_confirmed() {
    let steps = Pane::ExtensionInstance {
        name: crate::extension::STEP_SEQUENCER.into(),
        id: "steps".into(),
    };
    let keyboard = String::from("builtin/keyboard");
    let mut case = Case::new("preset-extensions");
    let status = case.directory.join("status.json");
    let before = r#"{"easy": false, "extensions": ["builtin/keyboard"]}"#;
    fs::write(&status, before).unwrap();
    let settings = |case: &Case| {
        let config = case.directory.join("config.toml");
        Settings::new(Ok(case.directory.join("status.json")), Ok(config))
    };
    case.editor().settings = settings(&case);
    case.editor().layout.extensions = vec![keyboard.clone()];
    let open = |case: &mut Case| {
        let presets = preset::parse(STEPS).unwrap();
        case.editor().open_layout_picker(Some(presets)).unwrap();
        case.press(Key::ArrowDown);
    };

    open(&mut case);
    case.harness.settle(DEFAULT);
    assert!(case.harness.in_tree(&steps));
    let editor = &case.harness.editor;
    let labels = editor.labels(&editor.layout);
    let title = steps.title(&[], &labels);
    assert!(case.harness.text(&title).is_some(), "{title} is not drawn");
    assert!(
        case.harness
            .editor
            .extensions
            .loaded()
            .contains(&("builtin", Ok(())))
    );
    case.press(Key::Escape);
    case.harness.settle(DEFAULT);
    assert!(!case.harness.in_tree(&steps));
    assert_eq!(
        case.editor().layout.extensions,
        std::slice::from_ref(&keyboard)
    );
    assert_eq!(
        case.editor().settings.extensions(),
        std::slice::from_ref(&keyboard)
    );
    assert_eq!(fs::read_to_string(&status).unwrap(), before);

    open(&mut case);
    case.press(Key::ArrowDown);
    let error = case.session().error.clone().unwrap();
    assert!(error.starts_with("No such DLL"), "{error}");
    case.press(Key::ArrowUp);
    case.press(Key::Enter);
    assert!(!case.editor().layout_picker.active());
    // The next startup.
    let on = [keyboard, crate::extension::STEP_SEQUENCER.into()];
    assert_eq!(settings(&case).extensions(), on);
    assert_eq!(crate::status::read(&status).unwrap()["easy"], false);
    let (_, saved) = persist::LayoutFile::open(&case.directory, true, &on);
    assert!(saved.tree.tiles.find_pane(&steps).is_some());
}

#[test]
fn a_script_opens_either_list_and_is_told_why_when_it_cannot() {
    let mut case = Case::new("preset-script");
    script_ui::enable(true);
    let ask = |case: &mut Case, api: &str| {
        script_ui::dispatch(api, &Value::Null).unwrap();
        case.editor().open_requested_layout_list();
    };
    for (api, presets) in [
        ("ui.layoutPresets.show", true),
        ("ui.layoutHistory.show", false),
    ] {
        ask(&mut case, api);
        assert_eq!(case.session().presets.is_some(), presets, "{api}");
        assert_eq!(script_ui::take_dialog(), None);
        case.press(Key::Escape);
    }

    let root = "[layout.root]\nview = 'log'\n";
    fs::write(case.directory.join("config.toml"), root).unwrap();
    let (file, layout) = persist::LayoutFile::open(&case.directory, false, &[]);
    case.editor().layout_file = Some(file);
    case.editor().layout = layout;
    for (api, title) in [
        ("ui.layoutPresets.show", "layout_preset_title"),
        ("ui.layoutHistory.show", "layout_history_title"),
    ] {
        ask(&mut case, api);
        assert!(!case.editor().layout_picker.active());
        let dialog = script_ui::take_dialog().expect(api);
        assert_eq!(dialog.title, t(title));
        assert_eq!(dialog.text, t("layout_history_auto_only"));
        assert!(case.editor().error.contains(&dialog.text));
        assert!(case.harness.in_tree(&Pane::Log));
    }
    script_ui::enable(false);
}

#[test]
fn an_extension_that_cannot_be_saved_is_reported() {
    let mut case = Case::new("preset-status");
    let status = case.directory.join("status.json");
    fs::write(&status, "{").unwrap();
    script_ui::enable(true);
    let presets = preset::parse(STEPS).unwrap();
    case.editor().open_layout_picker(Some(presets)).unwrap();
    case.press(Key::ArrowDown);
    case.press(Key::Enter);
    let dialog = script_ui::take_dialog().unwrap();
    assert!(dialog.text.contains("status.json"), "{}", dialog.text);
    assert_eq!(script_ui::take_dialog(), None);
    assert_eq!(fs::read_to_string(&status).unwrap(), "{");
    script_ui::enable(false);
}
