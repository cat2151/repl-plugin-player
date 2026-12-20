use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    fs::OpenOptions,
    mem::size_of,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM},
    Storage::FileSystem::{
        FILE_ID_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdInfo,
        GetFileInformationByHandleEx,
    },
    UI::WindowsAndMessaging::{
        EnumWindows, FLASHW_TRAY, FLASHWINFO, FlashWindowEx, GetForegroundWindow, GetPropW,
        IsIconic, IsWindowVisible, RemovePropW, SW_RESTORE, SetForegroundWindow, SetPropW,
        ShowWindowAsync,
    },
};
use windows_sys::core::BOOL;

/// A window property tied to the actual lock file, including when it is opened via an alias.
pub(super) struct Key(Vec<u16>);

impl Key {
    pub(super) fn read(path: &Path) -> Option<Self> {
        // Metadata access can coexist with the owner's exclusive open for writing.
        let file = OpenOptions::new()
            .access_mode(0)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .open(path)
            .ok()?;
        let mut info = FILE_ID_INFO::default();
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                (&mut info as *mut FILE_ID_INFO).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        };
        if ok == 0 {
            return None;
        }
        let id = u128::from_le_bytes(info.FileId.Identifier);
        let property = format!(
            "repl-plugin-player.gui.{:016x}.{id:032x}",
            info.VolumeSerialNumber
        );
        Some(Self(property.encode_utf16().chain([0]).collect()))
    }

    pub(super) fn activate_existing(&self) -> bool {
        struct Search<'a> {
            key: &'a Key,
            found: bool,
        }
        unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
            // EnumWindows calls synchronously with the live Search passed below.
            let search = unsafe { &mut *(data as *mut Search<'_>) };
            if unsafe {
                IsWindowVisible(hwnd) != 0 && !GetPropW(hwnd, search.key.0.as_ptr()).is_null()
            } {
                if unsafe { IsIconic(hwnd) } != 0 {
                    // Queue the restore on the owner's UI thread.
                    unsafe { ShowWindowAsync(hwnd, SW_RESTORE) };
                }
                activate(hwnd);
                search.found = true;
                return 0;
            }
            1
        }

        let mut search = Search {
            key: self,
            found: false,
        };
        unsafe { EnumWindows(Some(visit), (&mut search as *mut Search<'_>) as LPARAM) };
        search.found
    }
}

#[derive(Default)]
pub struct MainWindow {
    handle: isize,
    registration: Option<(HWND, Key)>,
    activation_attempted: bool,
}

impl MainWindow {
    /// Of a window that is not eframe's, for a test that stands in for it.
    pub fn of(handle: isize) -> Self {
        Self {
            handle,
            ..Self::default()
        }
    }

    /// `None` without a window: headless.
    pub fn handle(&self) -> Option<isize> {
        (self.handle != 0).then_some(self.handle)
    }

    pub(super) fn new(cc: &eframe::CreationContext<'_>, key: Option<Key>) -> Self {
        let handle = hwnd(cc);
        let registration = handle
            .zip(key)
            .filter(|(hwnd, key)| unsafe { SetPropW(*hwnd, key.0.as_ptr(), *hwnd) != 0 });
        Self {
            handle: handle.map_or(0, |hwnd| hwnd as isize),
            registration,
            activation_attempted: false,
        }
    }

    pub fn activate_on_show(&mut self, frame: &eframe::Frame) {
        if self.activation_attempted {
            return;
        }
        let Some(hwnd) = hwnd(frame) else {
            return;
        };
        // eframe only shows the window after the first frame is painted.
        if unsafe { IsWindowVisible(hwnd) } != 0 {
            self.activation_attempted = true;
            if unsafe { IsIconic(hwnd) } == 0 {
                activate(hwnd);
            }
        }
    }

    pub fn unregister(&mut self) {
        if let Some((hwnd, key)) = self.registration.take() {
            unsafe { RemovePropW(hwnd, key.0.as_ptr()) };
        }
    }
}

fn hwnd(window: &impl HasWindowHandle) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

fn activate(hwnd: HWND) {
    // Windows can deny activation depending on which process has foreground rights.
    unsafe {
        if GetForegroundWindow() != hwnd && SetForegroundWindow(hwnd) == 0 {
            FlashWindowEx(&FLASHWINFO {
                cbSize: size_of::<FLASHWINFO>() as u32,
                hwnd,
                dwFlags: FLASHW_TRAY,
                uCount: 3,
                dwTimeout: 0,
            });
        }
    }
}
