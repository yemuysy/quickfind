//! Register only our current executable, after the explicit user gesture.
//! An OS-level block never grants permission to change StartupApproved.
use quickfind::R as Result;
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::*, System::Registry::*};
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVAL: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const ERR: &str = "loginError";
const NAME: &str = "QuickFind";
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn read(key: &str, name: &str, binary: bool) -> Result<Option<Vec<u16>>> {
    let mut data = vec![0u16; 2048];
    let mut size = (data.len() * 2) as u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            if binary {
                RRF_RT_REG_BINARY
            } else {
                RRF_RT_REG_SZ
            },
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match code {
        ERROR_SUCCESS => {
            data.truncate(size as usize / 2);
            Ok(Some(data))
        }
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        _ => Err(ERR),
    }
}
fn set(key: &str, name: &str, value: Option<&str>) -> Result<()> {
    let code = unsafe {
        if let Some(v) = value {
            let data = wide(v);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (2 * data.len()) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr())
        }
    };
    if code == ERROR_SUCCESS || (value.is_none() && code == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(ERR)
    }
}
fn ours(k: &str, n: &str, v: &str) -> Result<bool> {
    match_owned(read(k, n, false)?, v)
}
fn match_owned(stored: Option<Vec<u16>>, v: &str) -> Result<bool> {
    match stored {
        None => Ok(false),
        Some(value) if value == wide(v) => Ok(true),
        _ => Err("loginConflict"),
    }
}
fn disabled() -> Result<bool> {
    Ok(blocked(read(APPROVAL, NAME, true)?.as_deref()))
}
fn blocked(data: Option<&[u16]>) -> bool {
    data.is_some_and(|buf| !matches!(buf.first().map(|v| v & 255), Some(2 | 6)))
}

fn command() -> Result<String> {
    let path = std::env::current_exe().map_err(|_| ERR)?;
    let path = path.to_str().ok_or(ERR)?;
    Ok(format!(r#""{path}" --login"#))
}
pub fn status() -> Result<(bool, bool)> {
    let cmd = command()?;
    Ok((ours(RUN, NAME, &cmd)?, disabled()?))
}
pub fn change(enable: bool) -> Result<()> {
    let cmd = command()?;
    let active = ours(RUN, NAME, &cmd)?;
    if enable && disabled()? {
        return Err("loginBlocked");
    }
    if enable && wide(&cmd).len() > 260 {
        return Err(ERR);
    }
    if active != enable {
        set(RUN, NAME, enable.then_some(cmd.as_str()))?;
    }
    if ours(RUN, NAME, &cmd)? != enable {
        return Err(ERR);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_claim_a_different_command() {
        let cmd = r#""D:\测试 程序\QuickFind.exe" --login"#;
        assert_eq!(match_owned(None, cmd), Ok(false));
        assert_eq!(match_owned(Some(wide(cmd)), cmd), Ok(true));
        for other in [
            r#""E:\QuickFind.exe" --login"#,
            r#""D:\测试 程序\QuickFind.exe""#,
            "",
        ] {
            assert_eq!(match_owned(Some(wide(other)), cmd), Err("loginConflict"));
        }
    }
    #[test]
    fn respect_disabled_and_unknown_startup_states() {
        assert!(!blocked(None));
        for flag in [2, 6] {
            assert!(!blocked(Some(&[flag, 0, 0])))
        }
        for flag in [0, 3, 7, 255] {
            assert!(blocked(Some(&[flag, 0, 0])))
        }
        assert!(blocked(Some(&[])));
    }
}
