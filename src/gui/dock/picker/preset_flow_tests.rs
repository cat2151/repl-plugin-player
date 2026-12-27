//! The presets of `layout-presets.toml`, whatever they are, and the ways from one preset
//! to the next.
use super::*;
use crate::{
    extension::{STEP_SEQUENCER, split},
    gui::{clip_panes::step_sequencer_focus, dock::global_keys_tests::notes_timeline},
    keybinds::{self, Command},
};
use serde_json::json;

const FLOW: &str = r#"
[[preset]]
name = "Alone"
[preset.root]
view = "editor"

[[preset]]
name = "Steps"
[preset.root]
view = "builtin/step-sequencer"
instance = "steps"

[[preset]]
name = "Beside"
[preset.root]
row = [{ view = "editor" }, { view = "log" }]
"#;

impl Case {
    /// Frames with the key pressed and released in the main window.
    fn stroke(&mut self, key: &str) {
        for pressed in [true, false] {
            let event = keybinds::key_event(key, pressed).unwrap();
            self.harness.frame(DEFAULT, vec![event]);
        }
        self.harness.settle(DEFAULT);
    }

    /// Confirms the preset of `FLOW` on `row`, counted from 1.
    fn choose(&mut self, row: usize) {
        let presets = preset::parse(FLOW).unwrap();
        self.editor().open_layout_picker(Some(presets)).unwrap();
        for _ in 0..row {
            self.press(Key::ArrowDown);
            self.harness.settle(DEFAULT);
        }
        assert_eq!(self.session().error, None);
        self.press(Key::Enter);
        assert!(!self.editor().layout_picker.active());
        self.harness.settle(DEFAULT);
    }

    /// The pane is in the front tab of its group.
    fn shows(&self, pane: &Pane) -> bool {
        let tree = &self.harness.editor.layout.tree;
        let tile = tree.tiles.find_pane(pane);
        tile.is_some_and(|tile| tree.active_tiles().contains(&tile))
    }
}

/// Every view written below `node`, as its pane.
fn written_panes(node: &toml::Value, panes: &mut Vec<Pane>) {
    match node {
        toml::Value::Table(table) => {
            if let Some(view) = table.get("view").and_then(toml::Value::as_str) {
                let fixed = file::VIEWS.iter().find(|(name, _)| *name == view);
                let instance = table.get("instance").and_then(toml::Value::as_str);
                panes.push(match (fixed, instance) {
                    (Some((_, pane)), _) => pane.clone(),
                    (None, Some(id)) => Pane::ExtensionInstance {
                        name: view.into(),
                        id: id.into(),
                    },
                    (None, None) => Pane::Extension(view.into()),
                });
            }
            (table.values()).for_each(|child| written_panes(child, panes));
        }
        toml::Value::Array(items) => items.iter().for_each(|item| written_panes(item, panes)),
        _ => {}
    }
}

#[test]
fn every_preset_of_the_file_shows_the_panes_it_names() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/layout-presets.toml");
    let file: toml::Table = toml::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let presets = file["preset"].as_array().unwrap();
    let mut no_tracks = notes_timeline(&[], 96000);
    no_tracks["tracks"] = json!([]);
    no_tracks["view"]["tracks"] = json!([]);
    let one_track = notes_timeline(&[(0, 60)], 96000);
    script_ui::enable(true);
    for (project, timeline) in [None, Some(no_tracks), Some(one_track)]
        .into_iter()
        .enumerate()
    {
        let mut case = Case::new(&format!("preset-file-{project}"));
        case.editor().timeline = timeline.map(Into::into);
        case.editor().startup.update(true, false);
        case.harness.settle(DEFAULT);
        script_ui::dispatch("ui.layoutPresets.show", &Value::Null).unwrap();
        case.editor().open_requested_layout_list();
        for preset in presets {
            case.press(Key::ArrowDown);
            case.harness.settle(DEFAULT);
            assert_eq!(case.session().error, None);
            let mut panes = vec![];
            written_panes(preset, &mut panes);
            assert!(!panes.is_empty(), "{preset}");
            for pane in panes {
                let editor = case.editor();
                assert!(editor.layout.has_pane(&pane), "{pane:?} of {preset}");
                // A pane the DLL does not have would be drawn as an error.
                if let Some((dll, name)) = pane.extension().and_then(|(view, _)| split(view)) {
                    let list = editor.extensions.list(dll).unwrap();
                    assert!(list.iter().any(|known| known.name == name), "{pane:?}");
                }
            }
        }
        case.press(Key::Enter);
        assert!(!case.editor().layout_picker.active());
        case.harness.settle(DEFAULT);
        assert_eq!(script_ui::take_dialog(), None);
    }
    script_ui::enable(false);
}

#[test]
fn a_pane_added_to_the_editor_alone_is_a_tab_away_and_another_preset_can_follow() {
    let mut case = Case::new("preset-flow-editor");
    case.editor().startup.update(true, false);
    script_ui::enable(true);
    case.choose(1);
    script_ui::dispatch("ui.showPane", &json!({"name": "console"})).unwrap();
    case.harness.settle(DEFAULT);
    assert!(case.shows(&Pane::Console) && !case.shows(&Pane::Editor));
    let next = keybinds::text(Command::NextTab);
    case.stroke(next);
    assert!(case.shows(&Pane::Editor) && !case.shows(&Pane::Console));
    case.stroke(next);
    assert!(case.shows(&Pane::Console));

    case.choose(3);
    assert!(case.shows(&Pane::Editor) && case.shows(&Pane::Log));
    assert!(!case.harness.in_tree(&Pane::Console));
    script_ui::enable(false);
}

#[test]
fn the_snippets_key_brings_the_editor_back_to_a_preset_without_it() {
    let mut case = Case::new("preset-flow-steps");
    case.editor().startup.update(true, false);
    case.choose(2);
    let steps = Pane::ExtensionInstance {
        name: STEP_SEQUENCER.into(),
        id: "steps".into(),
    };
    assert!(case.shows(&steps) && !case.harness.in_tree(&Pane::Editor));
    let focus = step_sequencer_focus(&(STEP_SEQUENCER.into(), Some("steps".into())));
    (case.harness.ctx).memory_mut(|memory| memory.request_focus(focus));
    case.harness.settle(DEFAULT);

    case.stroke(keybinds::text(Command::Snippets));
    assert!(case.editor().script_editor.snippets_open());
    assert!(case.shows(&Pane::Editor));
    case.stroke(keybinds::text(Command::SnippetClose));
    assert!(!case.editor().script_editor.snippets_open());

    case.choose(3);
    assert!(case.shows(&Pane::Editor) && case.shows(&Pane::Log));
    assert!(!case.harness.in_tree(&steps));
}
