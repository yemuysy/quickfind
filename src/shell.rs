//! Only resolved local paths reach the OS. No command strings or custom verbs from JS.
use quickfind::{library::actions::Action, R};
use std::path::Path;

#[cfg(windows)]
pub fn dispatch(owner: isize, path: &Path, action: Action) -> R<()> {
    use std::{os::windows::ffi::OsStrExt, ptr::null};
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_NO_ASSOCIATION, HWND},
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let owner = owner as HWND;
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    // A dedicated STA owns the Shell call. Keep the path and PIDL alive through dispatch.
    unsafe {
        if CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        ) < 0
        {
            return Err("shellError");
        }
        let _com = Apartment;
        let ok = match action {
            Action::Open | Action::Parent => {
                let mut exec = SHELLEXECUTEINFOW {
                    cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
                    fMask: SEE_MASK_NOASYNC,
                    hwnd: owner,
                    lpFile: wide.as_ptr(),
                    nShow: SW_SHOWNORMAL,
                    ..Default::default()
                };
                if ShellExecuteExW(&mut exec) != 0 {
                    true
                } else if GetLastError() == ERROR_NO_ASSOCIATION && path.is_file() {
                    let info = OPENASINFO {
                        pcszFile: wide.as_ptr(),
                        pcszClass: null(),
                        oaifInFlags: OAIF_EXEC,
                    };
                    SHOpenWithDialog(owner, &info) >= 0
                } else {
                    false
                }
            }
            Action::Reveal => {
                let item = ILCreateFromPathW(wide.as_ptr());
                if item.is_null() {
                    return Err("gone");
                }
                let result = SHOpenFolderAndSelectItems(item, 0, null(), 0);
                ILFree(item);
                result >= 0
            }
            Action::Properties => {
                SHObjectProperties(owner, SHOP_FILEPATH as u32, wide.as_ptr(), null()) != 0
            }
            _ => return Err("error"),
        };
        ok.then_some(()).ok_or("shellError")
    }
}

#[cfg(not(windows))]
pub fn dispatch(_owner: isize, path: &Path, action: Action) -> R<()> {
    if action == Action::Properties {
        return Err("shellError");
    }
    let target = if action == Action::Reveal {
        path.parent().ok_or("gone")?
    } else {
        path
    };
    #[cfg(target_os = "macos")]
    let tool = "open";
    #[cfg(not(target_os = "macos"))]
    let tool = "xdg-open";
    std::process::Command::new(tool)
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|_| "shellError")
}
