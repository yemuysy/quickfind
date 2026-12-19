//! One GUI and one writer per Windows session. A later launch only requests focus.
#[cfg(windows)]
pub fn acquire() -> std::io::Result<Option<std::os::windows::io::OwnedHandle>> {
    use std::{
        io,
        os::windows::io::{FromRawHandle, OwnedHandle},
        ptr::null,
    };
    use windows_sys::Win32::{Foundation::*, System::Threading::*};
    let name: Vec<u16> = r"Local\io.github.yemuysy.quickfind.focus.v1"
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: NUL-terminated name and a process-owned, auto-reset event.
    unsafe {
        let raw = CreateEventW(null(), 0, 0, name.as_ptr());
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let existing = GetLastError() == ERROR_ALREADY_EXISTS;
        let event = OwnedHandle::from_raw_handle(raw);
        if existing {
            if SetEvent(raw) == 0 {
                return Err(io::Error::last_os_error());
            }
            return Ok(None);
        }
        Ok(Some(event))
    }
}
#[cfg(windows)]
pub fn listen(app: &tauri::App, event: std::os::windows::io::OwnedHandle) -> std::io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use tauri::Manager;
    use windows_sys::Win32::{Foundation::WAIT_OBJECT_0, System::Threading::*};
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| std::io::Error::other("QuickFind"))?;
    std::thread::Builder::new()
        .name("quickfind-activate".into())
        .spawn(move || {
            // SAFETY: the worker holds the event through the wait. It ends with the GUI process.
            while unsafe { WaitForSingleObject(event.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0 {
                let w = window.clone();
                if window
                    .run_on_main_thread(move || {
                        let _ = w.unminimize();
                        let _ = w.show();
                        let _ = w.set_focus();
                        let _ = w.eval("window.focusQuery?.()");
                    })
                    .is_err()
                {
                    break;
                }
            }
        })?;
    Ok(())
}
