//! What the frames decide for a made-up editor; its handles belong to no window.
use super::*;
use crate::{
    control::plugin_ui::PluginUi,
    gui::dock::{
        Pane,
        harness::{DEFAULT, Harness},
        plugin_ui_regression::{active, hide_behind_neighbour},
    },
    single_instance::MainWindow,
};
use egui::{Event, Modifiers, PointerButton};

const SURGE: Pane = Pane::PluginUi(7);
const TITLE: &str = "Surge XT (CLAP)";
const MAIN: Hwnd = 1;

impl Harness {
    fn editor_of(&mut self, width: i32) {
        self.editor.plugin_uis.update(&[PluginUi {
            instance: 7,
            title: TITLE.into(),
            show_serial: 1,
            hwnd: 2,
            width,
            height: 300,
        }]);
        self.settle(DEFAULT);
    }

    fn placed(&self) -> &Placed {
        &self.editor.plugin_uis.containers.placed[&7]
    }

    fn shown(&self) -> Option<Shown> {
        self.placed().shown
    }
}

fn docked() -> Harness {
    let mut harness = Harness::new();
    harness.editor.main_window = MainWindow::of(MAIN);
    harness.settle(DEFAULT);
    harness.editor_of(600);
    harness.dock().unwrap();
    harness.heighten(&SURGE).unwrap();
    assert!(harness.shown().is_some() && harness.placed().parent == MAIN);
    harness
}

#[test]
fn an_editor_is_hidden_behind_a_tab_and_folded() {
    let mut harness = docked();
    let place = harness.shown();
    hide_behind_neighbour(&mut harness, &SURGE).unwrap();
    assert_eq!(harness.shown(), None);
    assert_eq!(harness.placed().parent, MAIN);
    harness.click_text(TITLE, PointerButton::Primary).unwrap();
    assert!(active(&harness, &SURGE));
    assert_eq!(harness.shown(), place);

    let tiles = &harness.editor.layout.tree.tiles;
    let tabs = tiles.parent_of(tiles.find_pane(&SURGE).unwrap()).unwrap();
    let fold = tiles.rect(tabs).unwrap().min + egui::vec2(12.0, 12.0);
    harness.click(fold, PointerButton::Primary);
    assert_eq!(harness.shown(), None);
    harness.click(fold, PointerButton::Primary);
    assert_eq!(harness.shown(), place);
}

#[test]
fn an_editor_gives_way_to_a_menu() {
    let mut harness = docked();
    let place = harness.shown();
    (harness.click_text(TITLE, PointerButton::Secondary)).unwrap();
    assert!(harness.text(crate::i18n::t("pane_float")).is_some());
    assert_eq!(harness.shown(), None);
    harness.click(egui::pos2(100.0, 400.0), PointerButton::Primary);
    assert_eq!(harness.shown(), place);
}

#[test]
fn an_editor_gives_way_while_a_tab_is_dragged() {
    let mut harness = docked();
    let place = harness.shown();
    let from = harness.text(TITLE).unwrap().center();
    let press = |at, pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.frame(DEFAULT, vec![Event::PointerMoved(from)]);
    harness.frame(DEFAULT, vec![press(from, true)]);
    assert_eq!(harness.shown(), place, "a click on the tab is no drag");
    let away = egui::pos2(100.0, 400.0);
    harness.frame(DEFAULT, vec![Event::PointerMoved(away)]);
    harness.frame(DEFAULT, vec![Event::PointerMoved(away)]);
    assert_eq!(harness.shown(), None);
    harness.frame(DEFAULT, vec![Event::PointerMoved(from)]);
    harness.frame(DEFAULT, vec![press(from, false)]);
    harness.settle(DEFAULT);
    assert_eq!(harness.shown(), place);
}

#[test]
fn a_resize_by_the_plugin_is_followed() {
    let mut harness = docked();
    let pane = harness.shown().unwrap().clip[2];
    harness.editor_of(pane - 50);
    assert_eq!(harness.shown().unwrap().clip[2], pane - 50);
}

#[cfg(windows)]
#[test]
fn a_plugin_that_grows_stays_within_the_pane() {
    use crate::gui::dock::plugin_ui_regression::hidden_window;
    use std::ptr::null_mut;
    use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::*};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowRgnBox(window: isize, rect: *mut RECT) -> i32;
    }
    let (main, container) = (hidden_window().unwrap(), hidden_window().unwrap());
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(container as _, &mut rect);
        let clip = [0, 0, rect.right, rect.bottom];
        let fits = Shown { at: [0, 0], clip };
        win32::place(container, true, main, Some(fits));
        let (width, height) = (rect.right + 100, rect.bottom + 50);
        SetWindowPos(container as _, null_mut(), 0, 0, width, height, SWP_NOMOVE);
        rect = RECT::default();
        GetWindowRgnBox(container, &mut rect);
        DestroyWindow(main as _);
        assert_eq!([rect.left, rect.top, rect.right, rect.bottom], clip);
    }
}

#[test]
fn containers_leave_a_window_that_goes_away() {
    const FLOAT: Hwnd = 3;
    let mut harness = Harness::new();
    harness.editor.main_window = MainWindow::of(MAIN);
    harness.settle(DEFAULT);
    let id = SURGE.viewport();
    let float = |harness: &mut Harness| {
        harness.editor_of(600);
        harness.editor.plugin_uis.stand_in(id, FLOAT);
        harness.settle(DEFAULT);
        assert_eq!(harness.placed().parent, FLOAT);
    };
    float(&mut harness);
    // The layout drops the window in the frame that docks the pane, and every window is
    // left out for a frame when the layout file is switched.
    harness.editor.layout.dock_window(id);
    harness.frame(DEFAULT, vec![]);
    assert_eq!(harness.placed().parent, MAIN);
    harness.float(&SURGE).unwrap();
    float(&mut harness);
    harness.editor.layout.switched = true;
    harness.frame(DEFAULT, vec![]);
    assert_eq!(harness.placed().parent, MAIN);
    assert_eq!(harness.shown(), None);
}
