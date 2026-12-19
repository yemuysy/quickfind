//! A transient Windows edit control for a cold hotkey wake. Only our UI thread
//! owns the handles. Text stays in memory and is never replayed as keystrokes.
use std::{
    cell::{Cell, RefCell},
    mem::size_of,
    ptr::null_mut,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            CreateFontIndirectW, DeleteObject, GetMonitorInfoW, MonitorFromWindow, HFONT,
            MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
        },
        UI::{
            Controls::{EM_GETSEL, EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETMARGINS, EM_SETSEL},
            HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi},
            Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_ESCAPE},
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
};
thread_local! {
 static FIELD:RefCell<Option<Field>>=const{RefCell::new(None)};
 static COMPOSING:Cell<bool>=const{Cell::new(false)};
 static CANCELED:Cell<bool>=const{Cell::new(false)};
}
struct Field {
    host: HWND,
    edit: HWND,
    font: HFONT,
}
impl Drop for Field {
    fn drop(&mut self) {
        // SAFETY: destroy child and parent on their owner thread before deleting the font.
        unsafe {
            DestroyWindow(self.host);
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
    }
}
#[derive(serde::Serialize)]
pub struct Input {
    pub text: String,
    pub start: u32,
    pub end: u32,
}
pub enum State {
    None,
    Cancel,
    Composing,
    Ready(Input),
}
const LIMIT: usize = 220;

unsafe extern "system" fn field_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // These two controls are owned by this thread. Never inspect any other input.
    match msg {
        WM_IME_STARTCOMPOSITION => COMPOSING.set(true),
        WM_IME_ENDCOMPOSITION => COMPOSING.set(false),
        WM_CLOSE => {
            CANCELED.set(true);
            ShowWindow(hwnd, SW_HIDE);
            return 0;
        }
        WM_KEYDOWN if w == VK_ESCAPE as usize && !COMPOSING.get() => {
            CANCELED.set(true);
            ShowWindow(GetParent(hwnd), SW_HIDE);
            return 0;
        }
        WM_CHAR if matches!(w, 13 | 27) => return 0,
        _ => {}
    }
    DefSubclassProc(hwnd, msg, w, l)
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().take(LIMIT).chain([0]).collect()
}
pub fn open(zh: bool, text: &str) {
    if FIELD.with(|f| f.borrow().is_some()) {
        return;
    }
    CANCELED.set(false);
    COMPOSING.set(false);
    // SAFETY: all strings live through the synchronous call. No raw pointer escapes
    // the UI thread or crosses the boundary between the native control and the page.
    unsafe {
        let mut screen = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(
            MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY),
            &mut screen,
        ) == 0
        {
            return;
        }
        let area = screen.rcWork;
        let title = if zh {
            w!("QuickFind · 搜索文件")
        } else {
            w!("QuickFind · Search files")
        };
        let host = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            title,
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            area.left,
            area.top,
            80,
            60,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if host.is_null() {
            return;
        }
        let mut field = Field {
            host,
            edit: null_mut(),
            font: null_mut(),
        };
        let dpi = GetDpiForWindow(host).max(96);
        let scale = |n: i32| n * dpi as i32 / 96;
        let width = scale(490).min(area.right - area.left);
        let height = scale(72);
        if SetWindowPos(
            host,
            null_mut(),
            area.left + (area.right - area.left - width) / 2,
            area.top + (area.bottom - area.top - height) / 3,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        ) == 0
        {
            return;
        }
        let mut r = RECT::default();
        if GetClientRect(host, &mut r) == 0 {
            return;
        }
        let edit = CreateWindowExW(
            0,
            w!("EDIT"),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            r.right,
            r.bottom,
            host,
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if edit.is_null() {
            return;
        }
        field.edit = edit;
        for handle in [host, edit] {
            if SetWindowSubclass(handle, Some(field_proc), 1, 0) == 0 {
                return;
            }
        }
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        if SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            (&mut metrics as *mut NONCLIENTMETRICSW).cast(),
            0,
            dpi,
        ) != 0
        {
            metrics.lfMessageFont.lfHeight = -scale(18);
            field.font = CreateFontIndirectW(&metrics.lfMessageFont);
            if !field.font.is_null() {
                SendMessageW(edit, WM_SETFONT, field.font as usize, 0);
            }
        }
        SendMessageW(edit, EM_SETLIMITTEXT, LIMIT, 0);
        let side = scale(12) as isize;
        SendMessageW(
            edit,
            EM_SETMARGINS,
            (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
            side | (side << 16),
        );
        let cue = if zh {
            w!("输入文件名…")
        } else {
            w!("Search filenames…")
        };
        SendMessageW(edit, EM_SETCUEBANNER, 1, cue as isize);
        ShowWindow(host, SW_SHOW);
        SetForegroundWindow(host);
        SetFocus(edit);
        if GetForegroundWindow() != host || GetFocus() != edit {
            return;
        }
        SendMessageW(edit, EM_SETSEL, 0, -1);
        FIELD.with(|f| *f.borrow_mut() = Some(field));
    }
}
pub fn dismiss() {
    FIELD.with(|f| {
        f.take();
    });
}
pub fn input() -> State {
    inspect(unsafe { GetForegroundWindow() })
}
fn inspect(foreground: HWND) -> State {
    FIELD.with(|f| {
        let borrowed = f.borrow();
        let Some(field) = borrowed.as_ref() else {
            return State::None;
        };
        // SAFETY: retrieve only our control's bounded UTF-16 value and selection.
        unsafe {
            if CANCELED.get() || foreground != field.host {
                return State::Cancel;
            }
            if COMPOSING.get() {
                return State::Composing;
            }
            let mut buf = [0u16; LIMIT + 1];
            let len = GetWindowTextW(field.edit, buf.as_mut_ptr(), buf.len() as i32);
            let sel = SendMessageW(field.edit, EM_GETSEL, 0, 0) as u32;
            State::Ready(Input {
                text: String::from_utf16_lossy(&buf[..len as usize]),
                start: sel & 65535,
                end: sel >> 16,
            })
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_our_hidden_edit_and_defer_composition() {
        // No activation, global key, clipboard or registered startup entry.
        let edit = unsafe {
            CreateWindowExW(
                0,
                w!("EDIT"),
                w!("old"),
                WS_POPUP,
                0,
                0,
                100,
                40,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        assert!(!edit.is_null());
        FIELD.with(|f| {
            *f.borrow_mut() = Some(Field {
                host: edit,
                edit,
                font: null_mut(),
            })
        });
        assert!(matches!(inspect(null_mut()), State::Cancel));
        unsafe {
            SendMessageW(edit, EM_SETSEL, 0, -1);
            SendMessageW(edit, WM_CHAR, '中' as usize, 0);
        }
        COMPOSING.set(true);
        assert!(matches!(inspect(edit), State::Composing));
        COMPOSING.set(false);
        let State::Ready(v) = inspect(edit) else {
            panic!("edit")
        };
        assert_eq!((&*v.text, v.start, v.end), ("中", 1, 1));
        dismiss();
        assert!(matches!(input(), State::None));
    }
}
