//! `F6` brings the focus into the Song pane, as into an event list pane, and the Song's keys
//! then move its cursor.
use crate::gui::dock::{
    file,
    harness::{Harness, DEFAULT},
};
use crate::keybinds;
use eframe::egui::{self, epaint::Shape, Color32, Rect};

const SONG: &str = crate::extension::SONG;
const LAYOUT: &str = r#"
[root]
row = [
  { width = 1, view = "editor" },
  { width = 1, view = "builtin/song", instance = "song" },
]
"#;

fn press(harness: &mut Harness, key: &str) {
    let event = |pressed| keybinds::key_event(key, pressed).unwrap();
    harness.frame(DEFAULT, vec![event(true)]);
    harness.frame(DEFAULT, vec![event(false)]);
    harness.settle(DEFAULT);
}

/// The Song cursor's frame.
fn cursor(harness: &Harness) -> Option<Rect> {
    fn find(shape: &Shape) -> Option<Rect> {
        match shape {
            Shape::Rect(r) if r.stroke.color == Color32::LIGHT_BLUE && r.stroke.width == 2.0 => {
                Some(r.rect)
            }
            Shape::Vec(shapes) => shapes.iter().find_map(find),
            _ => None,
        }
    }
    harness.shapes().iter().find_map(|s| find(&s.shape))
}

#[test]
fn f6_from_the_editor_reaches_the_song_and_its_keys_move_the_cursor() {
    let enabled = [SONG.to_owned()];
    let mut harness = Harness::with_extensions(&enabled);
    harness.editor.layout = file::read(LAYOUT, &enabled).unwrap();
    // The engine is ready, as `App::ui` finds it after startup.
    harness.editor.startup.update(true, false);
    harness.settle(DEFAULT);
    let editor = egui::Id::unique("script_text");
    (harness.ctx).memory_mut(|memory| memory.request_focus(editor));
    harness.settle(DEFAULT);
    assert_eq!(
        cursor(&harness),
        None,
        "a cursor while the editor has focus"
    );
    let focus = crate::gui::pattern_song::keys::focus_id(SONG, Some("song"));
    let focused = |harness: &Harness| harness.ctx.memory(|memory| memory.has_focus(focus));
    for _ in 0..3 {
        if focused(&harness) {
            break;
        }
        press(&mut harness, "F6");
    }
    assert!(focused(&harness), "F6 never gave the Song focus");
    let first = cursor(&harness).expect("no cursor on the focused Song");
    press(&mut harness, "L");
    let next = cursor(&harness).expect("l dropped the cursor");
    assert!(next.left() > first.left(), "l moved {first:?} to {next:?}");
}
