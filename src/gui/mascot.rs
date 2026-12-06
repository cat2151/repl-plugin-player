//! The app's side of the mascot: while the app runs, the mascot server draws only in the
//! mascot pane. The pane and its playback are the `builtin` DLL's.
#[cfg(all(test, windows))]
mod draw_tests;
pub(crate) mod mascot_regression;
#[cfg(all(test, windows))]
mod playback_tests;

/// Hold the Windows event while this GUI session owns the mascot display.
pub(super) fn register_app() -> Option<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::CreateEventW;

    // Match mascot-render-protocol's REPL_RUNNING_EVENT_NAME.
    let name: Vec<_> = r"Local\mascot-render-repl-running-v1"
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: The name is NUL-terminated and the default ACL is used.
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    // SAFETY: A non-null handle is owned by this GUI session.
    (!event.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(event) })
}
