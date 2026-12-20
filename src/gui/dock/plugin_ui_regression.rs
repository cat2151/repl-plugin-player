//! `--e2e dock-plugin-ui`: `showUI` of a real plug-in opens a pane in its own window, the
//! window's button docks it, `showUI` again selects its tab, and it is gone after the
//! tab's ×, `hideUI` and the instance's end.
//! Hidden windows stand in for the main window and the pane's own, so the editor's
//! container really moves between them without anything on the screen.
//! The test-owned cells are `tests/e2e/dock-plugin-ui.js`.
use super::{
    Pane,
    e2e_engine::{control, listen},
    harness::{DEFAULT, Harness},
};
use crate::{control::Control, e2e_script::Script, single_instance::MainWindow};
use eframe::egui::{self, Event, Modifiers, PointerButton};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Borrows the ready `app` as the editor's engine and hands it back.
pub(crate) fn run(app: Control, script: &Script) -> (Control, Result<(), String>) {
    let mut harness = Harness::new();
    harness.editor.control = Some(app);
    let result = check(&mut harness, script);
    let app = harness
        .editor
        .control
        .take()
        .expect("the engine stays in the editor");
    (app, result)
}

/// Runs a cell and gives the panes the frames to follow it.
fn cell(harness: &mut Harness, script: &Script, title: &str) -> Result<(), String> {
    control(harness)?.run(script.cell(title)?)?;
    listen(harness, 200)
}

/// Whether the pane is in the tree and in its own window.
fn expect(harness: &Harness, pane: &Pane, place: (bool, bool), after: &str) -> Result<(), String> {
    let floating = harness.editor.layout.floating_panes().contains(pane);
    let found = (harness.in_tree(pane), floating);
    if found == place {
        return Ok(());
    }
    Err(format!(
        "after {after} the pane is at {found:?} instead of {place:?}"
    ))
}

fn title(harness: &Harness, pane: &Pane) -> Result<String, String> {
    let labels = harness.editor.labels(&harness.editor.layout);
    labels
        .get(pane)
        .cloned()
        .ok_or("the pane is untitled".into())
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetFocus() -> *mut std::ffi::c_void;
    fn SetFocus(window: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
}

/// A window that is never shown.
pub(super) fn hidden_window() -> Result<isize, String> {
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let none = std::ptr::null_mut();
    let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
    let window = unsafe {
        let (class, size) = (class.as_ptr(), 1600);
        let title = std::ptr::null();
        CreateWindowExW(
            0,
            class,
            title,
            style,
            0,
            0,
            size,
            size,
            none,
            none,
            none,
            std::ptr::null(),
        )
    };
    match window as isize {
        0 => Err("no hidden window".into()),
        window => Ok(window),
    }
}

/// The container of the plug-in and the editor in it.
struct Native {
    container: isize,
    child: isize,
}

impl Native {
    fn read(harness: &mut Harness) -> Result<Self, String> {
        let uis = control(harness)?.plugin_uis().unwrap_or_default();
        let container = uis.first().ok_or("no open editor")?.hwnd;
        let child = unsafe { GetWindow(container as _, GW_CHILD) } as isize;
        Ok(Self { container, child })
    }

    /// As after a click into the editor.
    fn take_keys(&self) -> Result<(), String> {
        unsafe { SetFocus(self.child as _) };
        self.expect_keys(self.child, "a click into the editor")
    }

    fn expect_keys(&self, window: isize, after: &str) -> Result<(), String> {
        let found = unsafe { GetFocus() } as isize;
        if found == window {
            return Ok(());
        }
        Err(format!(
            "after {after} the keys go to {found} instead of {window}; the editor is {}",
            self.child
        ))
    }

    /// Both windows live, and the container is in `parent`. Below a hidden window
    /// `IsWindowVisible` is always false, so the style tells whether it is shown.
    fn expect(&self, parent: isize, shown: bool, after: &str) -> Result<(), String> {
        let [container, child] = [self.container, self.child].map(|window| window as _);
        let (alive, found) = unsafe {
            let style = GetWindowLongPtrW(container, GWL_STYLE) as u32;
            (
                IsWindow(container) != 0 && IsChild(container, child) != 0,
                (GetParent(container) as isize, style & WS_VISIBLE != 0),
            )
        };
        if alive && found == (parent, shown) {
            return Ok(());
        }
        Err(format!(
            "after {after} the container lives: {alive}, {found:?} instead of {:?}",
            (parent, shown)
        ))
    }
}

fn check(harness: &mut Harness, script: &Script) -> Result<(), String> {
    harness.settle(DEFAULT);
    let (main, float) = (hidden_window()?, hidden_window()?);
    harness.editor.main_window = MainWindow::of(main);
    control(harness)?.dock_plugin_uis()?;
    let id = control(harness)?.eval(script.cell("show")?, "E2E: show the editor")?;
    // JS numbers are doubles.
    let instance: f64 = id.parse().map_err(|_| format!("no instance: {id}"))?;
    let pane = Pane::PluginUi(instance as i32);
    listen(harness, 200)?;
    expect(harness, &pane, (false, true), "showUI")?;
    let title = title(harness, &pane)?;
    let native = Native::read(harness)?;
    native.expect(main, false, "showUI in a window not found yet")?;
    (harness.editor.plugin_uis).stand_in(pane.viewport(), float);
    listen(harness, 200)?;
    native.expect(float, true, "its window was found")?;

    harness.dock()?;
    expect(harness, &pane, (true, false), "the window's button")?;
    harness.heighten(&pane)?;
    native.expect(main, true, "the window's button")?;
    unsafe { DestroyWindow(float as _) };
    listen(harness, 200)?;
    native.expect(main, true, "the end of the window")?;
    native.take_keys()?;
    let Some(neighbour) = hide_behind_neighbour(harness, &pane) else {
        return Err("the docked pane has no tab beside it".into());
    };
    native.expect(main, false, "another tab was selected")?;
    native.expect_keys(main, "another tab was selected")?;
    cell(harness, script, "show")?;
    native.expect(main, true, "showUI behind another tab")?;
    if !active(harness, &pane) {
        return Err(format!("showUI left the pane behind {neighbour:?}"));
    }

    close_tab(harness, &title)?;
    expect(harness, &pane, (false, false), "the tab's ×")?;
    native.expect(main, false, "the tab's ×")?;
    let open = control(harness)?.plugin_uis().map(<[_]>::len);
    if open != Some(0) {
        return Err(format!("the tab's × left {open:?} editors open"));
    }

    for end in ["the window's ×", "hide", "dispose"] {
        cell(harness, script, "show")?;
        expect(harness, &pane, (false, true), "showUI of a closed editor")?;
        let float = hidden_window()?;
        (harness.editor.plugin_uis).stand_in(pane.viewport(), float);
        listen(harness, 100)?;
        native.expect(float, true, "showUI of a closed editor")?;
        native.take_keys()?;
        match end {
            "hide" | "dispose" => cell(harness, script, end)?,
            _ => close_tab(harness, &title)?,
        }
        expect(harness, &pane, (false, false), end)?;
        // The pane's window is gone right after the pane.
        unsafe { DestroyWindow(float as _) };
        if end != "dispose" {
            native.expect(main, false, end)?;
        }
        // The × was clicked, so the keys were in the pane's window already.
        if end == "hide" {
            native.expect_keys(main, end)?;
        }
    }
    control(harness)?.log.event(
        "dock_plugin_ui_acceptance",
        serde_json::json!({"title": title}),
    )
}

fn close_tab(harness: &mut Harness, title: &str) -> Result<(), String> {
    // An embedded window has its own title above the tab's.
    let tab = (harness.text_rects(title).pop()).ok_or("no tab of the editor")?;
    // The tab's × sits right of its title.
    let close = egui::pos2(tab.right() + 10.0, tab.center().y);
    // The engine is asked again before the next frame, as in the app: a frame that still
    // has the old list would hide what the closing one left undone.
    let press = |pressed| Event::PointerButton {
        pos: close,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for event in [Event::PointerMoved(close), press(true), press(false)] {
        harness.frame(DEFAULT, vec![event]);
    }
    listen(harness, 200)
}

/// Selects another tab of the pane's tabs.
pub(super) fn hide_behind_neighbour(harness: &mut Harness, pane: &Pane) -> Option<Pane> {
    let tiles = &mut harness.editor.layout.tree.tiles;
    let tile = tiles.find_pane(pane)?;
    let parent = tiles.parent_of(tile)?;
    let Some(egui_tiles::Tile::Container(egui_tiles::Container::Tabs(tabs))) =
        tiles.get_mut(parent)
    else {
        return None;
    };
    let other = *tabs.children.iter().find(|child| **child != tile)?;
    tabs.set_active(other);
    harness.settle(DEFAULT);
    if active(harness, pane) {
        return None;
    }
    let tiles = &harness.editor.layout.tree.tiles;
    tiles.get_pane(&other).cloned()
}

pub(super) fn active(harness: &Harness, pane: &Pane) -> bool {
    let tree = &harness.editor.layout.tree;
    (tree.tiles.find_pane(pane)).is_some_and(|tile| tree.active_tiles().contains(&tile))
}
