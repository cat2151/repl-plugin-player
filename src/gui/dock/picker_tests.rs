use super::*;
use crate::gui::dock::Pane;
use egui::{Event, Key, Modifiers, RawInput};
use std::{fs, path::PathBuf};

#[path = "picker/pin_tests.rs"]
mod pins;
#[path = "picker/preset_tests.rs"]
mod presets;

#[test]
fn preview_and_cancel_restore_the_input_and_confirm_writes_it_with_the_layout() {
    use crate::gui::{Editor, dock::harness::Harness, pane_inputs::Place};
    use serde_json::json;
    let directory = directory("inputs");
    let view = "builtin/note-flow";
    let key = (view.into(), None);
    let enabled = [view.to_owned()];
    let (source, _) = persist::LayoutFile::open(&directory, true, &enabled);
    let mut layout = crate::gui::dock::harness::every_pane(&enabled);
    let history = source.history_directory();
    layout.inputs = Some(
        [(
            key.clone(),
            Place {
                track: 0,
                port: None,
                step: None,
            },
        )]
        .into(),
    );
    history::save(&history, &layout).unwrap();
    layout.inputs.as_mut().unwrap().get_mut(&key).unwrap().track = 1;
    history::save(&history, &layout).unwrap();
    layout.inputs.as_mut().unwrap().clear();
    layout.folded_tabs.insert(vec![Pane::Editor]);
    let status = directory.join("status.json");
    fs::write(
        &status,
        r#"{"pane_inputs":[{"view":"builtin/note-flow","track":0}]}"#,
    )
    .unwrap();
    let mut harness = Harness::with_extensions(&enabled);
    harness.ctx.set_embed_viewports(true);
    let editor = &mut harness.editor;
    editor.layout_file = Some(source);
    editor.layout = layout;
    editor.open_pane_inputs(Some(status.clone()));
    editor.timeline = Some(json!({"tracks": [{"trackId": "first"}, {"trackId": "second"}]}).into());
    editor.follow_timeline();
    assert_eq!(editor.clip_panes.track(&key), None);

    let send = |editor: &mut Editor, key| {
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        harness
            .ctx
            .run_ui(
                RawInput {
                    events: vec![event(true), event(false)],
                    ..Default::default()
                },
                |ui| {
                    editor.show_layout_preview(ui.ctx());
                },
            )
            .drop_without_applying_deltas();
    };
    editor.open_layout_preview().unwrap();
    send(editor, Key::ArrowDown);
    send(editor, Key::ArrowDown);
    assert_eq!(editor.clip_panes.track(&key), Some("second"));
    assert!(editor.layout.folded_tabs.is_empty());
    assert!(!directory.join("layout-auto.toml").exists());
    editor.cancel_layout_preview();
    assert_eq!(editor.clip_panes.track(&key), None);
    assert_eq!(editor.layout.folded_tabs, [vec![Pane::Editor]].into());

    editor.open_layout_preview().unwrap();
    send(editor, Key::ArrowDown);
    send(editor, Key::ArrowDown);
    send(editor, Key::Enter);
    assert!(!editor.layout_picker.active());
    let (source, layout) = persist::LayoutFile::open(&directory, true, &enabled);
    assert!(layout.folded_tabs.is_empty());
    editor.layout_file = Some(source);
    editor.layout = layout;
    editor.open_pane_inputs(Some(status));
    assert_eq!(editor.clip_panes.track(&key), Some("second"));
    let entries = history::entries(&history).unwrap();
    assert_eq!(entries.len(), 3);
    // The archive created by confirming the preview explicitly records no input.
    editor.open_layout_preview().unwrap();
    send(editor, Key::ArrowDown);
    send(editor, Key::ArrowDown);
    assert_eq!(editor.clip_panes.track(&key), None);
    editor.cancel_layout_preview();
    assert_eq!(editor.clip_panes.track(&key), Some("second"));
    fs::remove_dir_all(&directory).unwrap();
}

const ORIGINAL: &str = r#"
[main]
x = 110
y = 90
width = 1000
height = 600

[root]
view = "editor"

[[window]]
view = "console"
x = 170
y = 130
width = 300
height = 220
"#;

fn directory(test: &str) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("rpp-layout-picker-{test}-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn key(
    ctx: &egui::Context,
    picker: &mut Picker,
    layout: &mut Layout,
    file: &mut persist::LayoutFile,
    key: Key,
) {
    let event = |pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(ctx, picker, layout, file, vec![event(true), event(false)]);
}

fn frame(
    ctx: &egui::Context,
    picker: &mut Picker,
    layout: &mut Layout,
    file: &mut persist::LayoutFile,
    events: Vec<Event>,
) {
    let input = RawInput {
        events,
        ..Default::default()
    };
    ctx.run_ui(input, |ui| {
        picker.show(ui.ctx(), layout, file);
    })
    .drop_without_applying_deltas();
}

fn drawn_labels(ctx: &egui::Context, session: &mut Session) -> Vec<String> {
    fn collect(shape: &egui::Shape, labels: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => labels.push(text.galley.text().to_owned()),
            egui::Shape::Vec(children) => children.iter().for_each(|shape| collect(shape, labels)),
            _ => {}
        }
    }
    let output = ctx.run_ui(RawInput::default(), |ui| {
        session.list(ui);
    });
    let mut labels = vec![];
    for shape in &output.shapes {
        collect(&shape.shape, &mut labels);
    }
    output.drop_without_applying_deltas();
    labels
}

#[test]
fn names_replace_timestamps_in_the_list_and_f2_shows_the_saved_timestamp() {
    let directory = directory("name-labels");
    let (mut file, mut layout) = persist::LayoutFile::open(&directory, true, &[]);
    let history = file.history_directory();
    fs::create_dir_all(&history).unwrap();
    let named = "2026-05-08_17-32-01_001";
    let unnamed = "2026-05-08_17-32-00_001";
    fs::write(
        history.join(format!("{named}.toml")),
        format!("name = \"Work\"\n{ORIGINAL}"),
    )
    .unwrap();
    fs::write(
        history.join(format!("{unnamed}.toml")),
        "[root]\nview = 'console'\n",
    )
    .unwrap();
    let mut picker = Picker::default();
    picker.open(&layout, Some(&file), None).unwrap();
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    let labels = drawn_labels(&ctx, picker.0.as_mut().unwrap());
    assert!(labels.iter().any(|label| label == "Work"));
    assert!(labels.iter().any(|label| label == unnamed));
    assert!(!labels.iter().any(|label| label.contains(named)));

    key(&ctx, &mut picker, &mut layout, &mut file, Key::ArrowDown);
    key(&ctx, &mut picker, &mut layout, &mut file, Key::ArrowDown);
    key(&ctx, &mut picker, &mut layout, &mut file, Key::F2);
    let labels = drawn_labels(&ctx, picker.0.as_mut().unwrap());
    assert!(labels.iter().any(|label| label == named));
    key(&ctx, &mut picker, &mut layout, &mut file, Key::Escape);
    let labels = drawn_labels(&ctx, picker.0.as_mut().unwrap());
    assert!(!labels.iter().any(|label| label.contains(named)));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn arrows_preview_escape_restores_and_enter_survives_reopening_the_source() {
    let directory = directory("keyboard");
    let path = directory.join("layout-auto.toml");
    fs::write(&path, ORIGINAL).unwrap();
    let (mut file, mut layout) = persist::LayoutFile::open(&directory, true, &[]);
    layout.inputs = Some(Default::default());
    let console = Pane::Console.viewport();
    let moved = egui::Rect::from_min_size(egui::pos2(205.0, 135.0), egui::vec2(320.0, 230.0));
    layout.seen.insert(console, moved);
    let before = file::write(&layout);
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    let mut picker = Picker::default();
    let press =
        |picker: &mut Picker, layout: &mut Layout, file: &mut persist::LayoutFile, which| {
            key(&ctx, picker, layout, file, which);
        };

    picker.open(&layout, Some(&file), None).unwrap();
    assert_eq!(layout.floating_panes(), [Pane::Console]);
    press(&mut picker, &mut layout, &mut file, Key::ArrowDown);
    assert!(layout.floating_panes().is_empty());
    assert_eq!(layout.main.size, [1250.0, 800.0]);
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    assert!(!file.history_directory().exists());
    press(&mut picker, &mut layout, &mut file, Key::Escape);
    assert!(!picker.active());
    assert_eq!(layout.placed[&console], moved);
    assert_eq!(file::write(&layout), before);
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);

    picker.open(&layout, Some(&file), None).unwrap();
    press(&mut picker, &mut layout, &mut file, Key::ArrowDown);
    assert!(layout.floating_panes().is_empty());
    press(&mut picker, &mut layout, &mut file, Key::ArrowUp);
    assert!(picker.active());
    assert_eq!(layout.placed[&console], moved);
    assert_eq!(file::write(&layout), before);
    press(&mut picker, &mut layout, &mut file, Key::Enter);
    assert!(!picker.active());
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    assert!(!file.history_directory().exists());

    picker.open(&layout, Some(&file), None).unwrap();
    press(&mut picker, &mut layout, &mut file, Key::ArrowDown);
    press(&mut picker, &mut layout, &mut file, Key::Enter);
    assert!(!picker.active());
    let (_, mut layout) = persist::LayoutFile::open(&directory, true, &[]);
    assert!(layout.floating_panes().is_empty());
    let entries = history::entries(&file.history_directory()).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(fs::read_to_string(&entries[0].path).unwrap(), before);

    picker.open(&layout, Some(&file), None).unwrap();
    press(&mut picker, &mut layout, &mut file, Key::ArrowDown);
    press(&mut picker, &mut layout, &mut file, Key::ArrowDown);
    assert_eq!(layout.floating_panes(), [Pane::Console]);
    press(&mut picker, &mut layout, &mut file, Key::Enter);
    assert!(!picker.active());
    let (mut file, layout) = persist::LayoutFile::open(&directory, true, &[]);
    assert_eq!(layout.placed[&console], moved);
    file.finish(&layout).unwrap();
    assert_eq!(
        history::entries(&file.history_directory()).unwrap().len(),
        2
    );
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn naming_the_original_from_the_picker_keeps_it_open_and_reuses_the_archive() {
    let directory = directory("name-original");
    let path = directory.join("layout-auto.toml");
    fs::write(&path, ORIGINAL).unwrap();
    let (mut file, mut layout) = persist::LayoutFile::open(&directory, true, &[]);
    let mut picker = Picker::default();
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    picker.open(&layout, Some(&file), None).unwrap();
    key(&ctx, &mut picker, &mut layout, &mut file, Key::F2);
    frame(&ctx, &mut picker, &mut layout, &mut file, vec![]);
    frame(
        &ctx,
        &mut picker,
        &mut layout,
        &mut file,
        vec![Event::Text("普段の作業用".into())],
    );
    key(&ctx, &mut picker, &mut layout, &mut file, Key::Enter);
    let session = picker.0.as_ref().unwrap();
    assert!(session.name_edit.is_none());
    assert_eq!(session.original_name(), Some("普段の作業用"));
    assert_eq!(session.entries.len(), 1);
    let archive = session.entries[0].path.clone();
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    assert_eq!(layout.floating_panes(), [Pane::Console]);

    key(&ctx, &mut picker, &mut layout, &mut file, Key::F2);
    frame(&ctx, &mut picker, &mut layout, &mut file, vec![]);
    key(&ctx, &mut picker, &mut layout, &mut file, Key::Escape);
    assert!(picker.0.as_ref().unwrap().name_edit.is_none());
    key(&ctx, &mut picker, &mut layout, &mut file, Key::ArrowDown);
    key(&ctx, &mut picker, &mut layout, &mut file, Key::Enter);
    assert!(!picker.active());
    let entries = history::entries(&file.history_directory()).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, archive);
    assert_eq!(entries[0].name(), Some("普段の作業用"));

    picker.open(&layout, Some(&file), None).unwrap();
    key(&ctx, &mut picker, &mut layout, &mut file, Key::ArrowDown);
    key(&ctx, &mut picker, &mut layout, &mut file, Key::ArrowDown);
    assert_eq!(layout.floating_panes(), [Pane::Console]);
    assert_eq!(
        picker.0.as_ref().unwrap().selected_name(),
        Some("普段の作業用")
    );
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn failed_archive_prevents_confirmation_and_cancel_can_still_restore() {
    let directory = directory("blocked");
    let path = directory.join("layout-auto.toml");
    fs::write(&path, ORIGINAL).unwrap();
    let (mut file, mut layout) = persist::LayoutFile::open(&directory, true, &[]);
    let mut picker = Picker::default();
    picker.open(&layout, Some(&file), None).unwrap();
    fs::write(file.history_directory(), "").unwrap();
    picker.apply_input(
        Input {
            selected: INITIAL_ROW,
            confirm: true,
            cancel: false,
        },
        &mut layout,
        &mut file,
    );
    assert!(picker.active());
    assert!(picker.0.as_ref().unwrap().error.is_some());
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    picker.cancel(&mut layout);
    assert_eq!(layout.floating_panes(), [Pane::Console]);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn confirming_a_preview_keeps_an_external_edit_to_the_active_file() {
    let directory = directory("external-edit");
    let path = directory.join("layout-auto.toml");
    fs::write(&path, ORIGINAL).unwrap();
    let (mut file, mut layout) = persist::LayoutFile::open(&directory, true, &[]);
    let mut picker = Picker::default();
    picker.open(&layout, Some(&file), None).unwrap();
    let edited = format!("# external edit\n{ORIGINAL}");
    fs::write(&path, &edited).unwrap();
    picker.apply_input(
        Input {
            selected: INITIAL_ROW,
            confirm: true,
            cancel: false,
        },
        &mut layout,
        &mut file,
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), edited);
    assert_eq!(
        picker.0.unwrap().error.as_deref(),
        Some(t("layout_history_source_changed")),
    );
    fs::remove_dir_all(directory).unwrap();
}
