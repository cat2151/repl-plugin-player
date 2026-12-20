//! Puts the native containers of the plug-in editors where the frame left room for them.
use super::{
    PluginUis,
    place::{self, Covers, Shown},
};
use crate::gui::{Editor, dock::Layout};
use eframe::egui;
use std::collections::HashMap;

/// A window handle as a number; 0 is none.
type Hwnd = isize;

#[derive(Default)]
pub(super) struct Containers {
    /// The OS windows found by their titles. A title changes a frame after the window is
    /// asked to, so one is searched for once.
    found: HashMap<egui::ViewportId, Hwnd>,
    /// The windows drawn in this frame that can hold editors.
    windows: HashMap<egui::ViewportId, Hwnd>,
    /// Where each editor was drawn in this frame.
    drawn: HashMap<i32, (egui::ViewportId, Shown)>,
    placed: HashMap<i32, Placed>,
}

struct Placed {
    hwnd: Hwnd,
    /// The host hides a container on its own, and `showUI` leaves it hidden.
    show_serial: i64,
    parent: Hwnd,
    shown: Option<Shown>,
}

impl PluginUis {
    /// Takes `hwnd` as the OS window `id`, for a test without OS windows.
    pub(in crate::gui::dock) fn stand_in(&mut self, id: egui::ViewportId, hwnd: Hwnd) {
        self.containers.found.insert(id, hwnd);
    }

    /// The OS window `id` with `title`, once all of it was drawn.
    pub(in crate::gui::dock) fn finish_float(
        &mut self,
        ctx: &egui::Context,
        id: egui::ViewportId,
        title: &str,
    ) {
        let found = self.containers.found.get(&id).copied();
        let hwnd = found.or_else(|| crate::gui::dock::owner::find(title));
        self.containers.found.extend(hwnd.map(|hwnd| (id, hwnd)));
        self.finish_window(ctx, id, hwnd);
    }

    /// Takes the rooms the panes of `window` left, after everything in it was drawn.
    fn finish_window(&mut self, ctx: &egui::Context, window: egui::ViewportId, hwnd: Option<Hwnd>) {
        let dragging = self.dragging.remove(&window);
        let rooms: Vec<_> = (self.rooms)
            .extract_if(.., |room| room.window == window)
            .collect();
        let Some(hwnd) = hwnd else {
            return;
        };
        self.containers.windows.insert(window, hwnd);
        let covers = Covers::read(ctx, dragging);
        for room in rooms {
            let Some(ui) = self.open.iter().find(|ui| ui.instance == room.instance) else {
                continue;
            };
            let size = [ui.width, ui.height];
            if let Some(shown) = place::shown(&room, size, ctx.pixels_per_point(), &covers) {
                (self.containers.drawn).insert(room.instance, (window, shown));
            }
        }
        // winit never takes the keys back from a child window that was clicked.
        if ctx.input(|input| input.pointer.any_pressed()) {
            win32::take_keys_back(hwnd);
        }
    }

    /// Moves the containers. A window not drawn in this frame, or no longer in `layout`,
    /// is about to be destroyed along with its child windows, so none stays in one. Nor does
    /// the container of a closed editor: the window closes with its last pane.
    fn place(&mut self, main: Hwnd, layout: &Layout) {
        let Containers {
            found,
            windows,
            drawn,
            placed,
        } = &mut self.containers;
        windows.retain(|id, _| {
            *id == egui::ViewportId::ROOT || layout.floating.iter().any(|float| float.id == *id)
        });
        for ui in &self.open {
            let old = placed.get(&ui.instance);
            if old.is_none_or(|p| (p.hwnd, p.show_serial) != (ui.hwnd, ui.show_serial)) {
                let new = Placed {
                    hwnd: ui.hwnd,
                    show_serial: ui.show_serial,
                    parent: 0,
                    shown: None,
                };
                placed.insert(ui.instance, new);
            }
        }
        placed.retain(|instance, container| {
            let open = self.open.iter().any(|ui| ui.instance == *instance);
            let place = (drawn.remove(instance).filter(|_| open))
                .and_then(|(window, shown)| Some((*windows.get(&window)?, shown)));
            let (parent, shown) = match place {
                Some((parent, shown)) => (parent, Some(shown)),
                None if open && windows.values().any(|hwnd| *hwnd == container.parent) => {
                    (container.parent, None)
                }
                None => (main, None),
            };
            if (container.parent, container.shown) != (parent, shown) {
                win32::place(container.hwnd, container.parent != parent, parent, shown);
                (container.parent, container.shown) = (parent, shown);
            }
            open
        });
        found.retain(|id, _| windows.contains_key(id));
        windows.clear();
        drawn.clear();
    }
}

impl Editor {
    /// The last step of a frame: what covers the panes has been drawn.
    pub(in crate::gui) fn place_plugin_containers(&mut self, ctx: &egui::Context) {
        let Some(main) = self.main_window.handle() else {
            self.plugin_uis.rooms.clear();
            return;
        };
        (self.plugin_uis).finish_window(ctx, egui::ViewportId::ROOT, Some(main));
        self.plugin_uis.place(main, &self.layout);
    }
}

#[cfg(windows)]
mod win32 {
    use super::{Hwnd, Shown};
    use std::{ffi::c_void, ptr::null_mut};
    use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::*};

    type Handle = *mut c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetFocus() -> Handle;
        fn SetFocus(window: Handle) -> Handle;
        fn SetWindowRgn(window: Handle, region: Handle, redraw: i32) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> Handle;
    }

    /// The container keeps its size, which follows the plug-in alone: the one listed can
    /// be older than a resize of this frame.
    pub fn place(window: Hwnd, reparent: bool, parent: Hwnd, shown: Option<Shown>) {
        let window = window as Handle;
        unsafe {
            if IsWindow(window) == 0 {
                return;
            }
            if reparent || shown.is_none() {
                ShowWindow(window, SW_HIDE);
            }
            if reparent {
                adopt(window, parent as Handle);
            }
            // Windows leaves the keys in a hidden window.
            if (reparent || shown.is_none()) && has_keys(window) {
                SetFocus(parent as Handle);
            }
            let Some(Shown { at: [x, y], clip }) = shown else {
                return;
            };
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(window, null_mut(), x, y, 0, 0, flags);
            let [left, top, right, bottom] = clip;
            // Also around the whole editor: a plug-in can grow past a pane that just fit it.
            // The system owns the region from here on.
            SetWindowRgn(window, CreateRectRgn(left, top, right, bottom), 1);
            ShowWindow(window, SW_SHOWNA);
        }
    }

    fn client_size(window: Handle) -> (i32, i32) {
        let mut rect = RECT::default();
        unsafe { GetClientRect(window, &mut rect) };
        (rect.right, rect.bottom)
    }

    /// A child window has no frame, so the client area changes unless it is set again.
    unsafe fn adopt(window: Handle, parent: Handle) {
        let (width, height) = client_size(window);
        let style = (WS_CHILD | WS_CLIPCHILDREN) as isize;
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        unsafe {
            SetWindowLongPtrW(window, GWL_STYLE, style);
            SetParent(window, parent);
            SetWindowPos(window, null_mut(), 0, 0, width, height, flags);
        }
    }

    pub fn take_keys_back(window: Hwnd) {
        let window = window as Handle;
        unsafe {
            if IsChild(window, GetFocus()) != 0 {
                SetFocus(window);
            }
        }
    }

    fn has_keys(window: Handle) -> bool {
        unsafe {
            let focus = GetFocus();
            focus == window || IsChild(window, focus) != 0
        }
    }
}

#[cfg(not(windows))]
mod win32 {
    pub fn place(_: super::Hwnd, _: bool, _: super::Hwnd, _: Option<super::Shown>) {}
    pub fn take_keys_back(_: super::Hwnd) {}
}

#[cfg(test)]
#[path = "container_tests.rs"]
mod tests;
