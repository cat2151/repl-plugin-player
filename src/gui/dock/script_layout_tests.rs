use super::super::{Pane, harness::Harness, history};
use super::*;
use serde_json::{Value, json};

const VIEWS: [&str; 5] = [
    "builtin/note-flow",
    "builtin/scope",
    "builtin/lissajous",
    "builtin/spectrum",
    "builtin/spectrogram",
];

fn request(tracks: &[&str]) -> Value {
    let column: Vec<_> = tracks
        .iter()
        .map(|track| {
            let row: Vec<_> = VIEWS
                .iter()
                .map(|view| {
                    let input = if *view == "builtin/note-flow" {
                        json!({"trackId": track})
                    } else {
                        json!({"trackId": track, "direction": "output", "bus": 0})
                    };
                    json!({"view": view, "instance": track, "input": input})
                })
                .collect();
            json!({"row": row})
        })
        .collect();
    json!({"root":{"row":[
        {"tabs":[{"view":"editor", "active":true}, {"view":"main"}], "width":1},
        {"column": column, "width":3}
    ]}})
}

#[test]
fn replacement_draws_and_binds_the_tree_and_archives_the_previous_layout() {
    let directory = std::env::temp_dir().join(format!("rpp-script-layout-{}", std::process::id()));
    let extensions = VIEWS.map(str::to_owned);
    let mut harness = Harness::with_extensions(&extensions);
    super::super::harness::write_every_pane(&directory, &extensions);
    let (source, mut original) = persist::LayoutFile::open(&directory, true, &extensions);
    original.inputs = Some(Default::default());
    harness.editor.layout_file = Some(source);
    let tracks = ["part-b", "part-a", "part-d", "part-c"];
    harness.editor.timeline =
        Some(json!({"tracks": tracks.map(|id| json!({"trackId": id}))}).into());
    harness.editor.follow_timeline();
    script_ui::enable(true);
    script_ui::set_enabled_extensions(&extensions);
    script_ui::dispatch("ui.replaceLayout", &request(&tracks)).unwrap();
    harness.settle(egui::vec2(1600.0, 900.0));
    assert!(harness.editor.error.is_empty(), "{}", harness.editor.error);
    let tiles = &harness.editor.layout.tree.tiles;
    let rect = |pane| tiles.rect(tiles.find_pane(&pane).unwrap()).unwrap();
    let editor = rect(Pane::Editor);
    let mut previous_bottom = editor.top();
    for track in tracks {
        let mut right = editor.right();
        let mut bottom = 0.0;
        for view in VIEWS {
            let pane = Pane::ExtensionInstance {
                name: view.into(),
                id: track.into(),
            };
            let rect = rect(pane);
            assert!(right <= rect.left() && previous_bottom <= rect.top());
            right = rect.right();
            bottom = rect.bottom();
            let key = (view.into(), Some(track.into()));
            if view == "builtin/note-flow" {
                assert_eq!(harness.editor.clip_panes.track(&key), Some(track));
            } else {
                assert_eq!(
                    harness.editor.scope_panes.label(&key),
                    harness.editor.scope_panes.track_label(track)
                );
            }
        }
        previous_bottom = bottom;
    }
    let snapshots = history::entries(&directory.join("layouts")).unwrap();
    assert!(history::original_entry(&snapshots, &original).is_some());

    script_ui::dispatch("ui.replaceLayout", &request(&tracks[..2])).unwrap();
    harness.settle(egui::vec2(1600.0, 900.0));
    let (_, reopened) = persist::LayoutFile::open(&directory, true, &extensions);
    let assert_reduced = |layout: &Layout| {
        let panes = layout.extension_instances();
        assert_eq!(panes.len(), 10);
        assert!(
            panes
                .iter()
                .all(|(_, id)| tracks[..2].contains(&id.unwrap()))
        );
    };
    assert_reduced(&harness.editor.layout);
    assert_reduced(&reopened);
    assert_eq!(reopened.inputs.as_ref().unwrap().len(), 10);
    script_ui::enable(false);
    std::fs::remove_dir_all(&directory).unwrap();
}
