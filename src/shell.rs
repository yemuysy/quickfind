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
    // An opener can stay alive while the viewer is running. Allow one
    // outstanding wait, with no queue or per-request waiter thread.
    static SLOT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    #[cfg(target_os = "macos")]
    let tool = "open";
    #[cfg(not(target_os = "macos"))]
    let tool = "xdg-open";
    run_opener(&SLOT, Path::new(tool), path, action)
}

#[cfg(not(windows))]
fn run_opener(slot: &std::sync::Mutex<()>, tool: &Path, path: &Path, action: Action) -> R<()> {
    use std::process::{Command, Stdio};
    let target = match action {
        Action::Open | Action::Parent => path,
        Action::Reveal => path.parent().ok_or("gone")?,
        _ => return Err("shellError"),
    };
    let _busy = slot.try_lock().map_err(|_| "shellError")?;
    let status = Command::new(tool)
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "shellError")?;
    status.success().then_some(()).ok_or("shellError")
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, sync::Mutex};

    #[test]
    fn unix_opener_waits_for_exit_and_limits_concurrent_waits() {
        let tmp = tempfile::tempdir().unwrap();
        let tool = tmp.path().join("test opener");
        let log = tmp.path().join("test opener.receipt");
        let target = tmp.path().join(r"测试 \a 'b' $HOME ;.txt");
        let gate = Mutex::new(());
        let open = |p: &Path, action| run_opener(&gate, &tool, p, action);
        assert_eq!(open(&target, Action::Open), Err("shellError"));
        fs::write(
            &tool,
            r#"#!/bin/sh
set -eu
[ "$#" = 1 ] || exit 64
printf '%s\n%s\n' "$$" "$1" > "$0.receipt"
case "$1" in */fail) exit 37;; esac
"#,
        )
        .unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o700)).unwrap();
        {
            let _busy = gate.lock().unwrap();
            assert_eq!(open(&target, Action::Open), Err("shellError"));
            assert!(!log.exists());
        }
        let receipt = |expected: &Path| {
            let text = fs::read_to_string(&log).unwrap();
            let (pid, arg) = text.split_once('\n').unwrap();
            assert_eq!(arg.strip_suffix('\n'), expected.to_str());
            let _pid: u32 = pid.parse().unwrap();
            #[cfg(target_os = "linux")]
            assert!(!Path::new("/proc").join(pid).exists(), "child not reaped");
        };
        let fail = tmp.path().join("fail");
        assert_eq!(open(&fail, Action::Open), Err("shellError"));
        receipt(&fail);
        open(&target, Action::Open).unwrap();
        receipt(&target);
        open(&target, Action::Reveal).unwrap();
        receipt(tmp.path());
        open(tmp.path(), Action::Parent).unwrap();
        receipt(tmp.path());
        // Both fail before creating a command. No desktop tool is invoked.
        assert_eq!(dispatch(0, Path::new("/"), Action::Reveal), Err("gone"));
        assert_eq!(dispatch(0, &target, Action::Properties), Err("shellError"));
    }
}
