//! The index and wake sources outlive a closed WebView, but only by opt-in.
use crate::{entry, hotkey::Keys, login, state, Shared};
use quickfind::R;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::*},
        Mutex,
    },
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, WebviewWindow,
};
const ERR: &str = "saveFailed";
const TRAY: &str = "quickfind";
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preferences {
    background: bool,
    remember_key: bool,
}
fn location() -> R<PathBuf> {
    Ok(dirs::data_local_dir()
        .ok_or(ERR)?
        .join("QuickFind")
        .join("background-v1.json"))
}
fn read(path: &Path) -> R<Preferences> {
    match fs::read(path) {
        Ok(content) => serde_json::from_slice(&content).map_err(|_| ERR),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Preferences::default()),
        _ => Err(ERR),
    }
}
fn write(path: &Path, prefs: Preferences) -> R<()> {
    let dir = path.parent().ok_or(ERR)?;
    fs::create_dir_all(dir).map_err(|_| ERR)?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|_| ERR)?;
    file.write_all(&serde_json::to_vec(&prefs).map_err(|_| ERR)?)
        .map_err(|_| ERR)?;
    file.persist(path).map_err(|_| ERR)?;
    Ok(())
}
pub fn approved_login() -> bool {
    location()
        .and_then(|p| read(&p))
        .is_ok_and(|p| p.background)
        && login::status() == Ok((true, false))
}
#[derive(Default)]
struct Runtime {
    prefs: Mutex<Preferences>,
    active: AtomicBool,
    shutdown: AtomicBool,
    hidden: AtomicBool,
    first: AtomicBool,
    pending_prefs: AtomicBool,
    resume: AtomicBool,
    zh: AtomicBool,
    idle: AtomicU64,
    timer: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    tray_check: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    discarding: AtomicBool,
    initialized: AtomicBool,
    creating: AtomicBool,
    in_handoff: AtomicBool,
    damaged: AtomicBool,
    error: Mutex<Option<&'static str>>,
    last: Mutex<Option<Value>>,
}
struct Items(Vec<MenuItem<tauri::Wry>>);
const LABELS: [(&str, &str, &str); 4] = [
    ("find", "打开搜索", "Open Search"),
    ("pause", "暂停实时更新", "Pause Live Updates"),
    ("settings", "设置…", "Settings…"),
    ("quit", "完全退出 QuickFind", "Quit QuickFind"),
];
fn act(app: &AppHandle, id: &str) {
    match id {
        "find" => wake(app, false),
        "settings" => wake(app, true),
        "pause" => {
            let _ = pause(app);
        }
        "quit" => quit(app),
        _ => {}
    }
}
// The tray library can return Ok before Explorer accepts NIM_ADD. It retries
// on TaskbarCreated. Confirm the result after that broadcast and each close,
// without polling while idle or modifying Explorer's own windows.
mod taskbar {
    use super::*;
    use std::cell::{Cell, RefCell};
    use windows_sys::{
        core::w,
        Win32::{
            Foundation::HWND,
            UI::{
                Shell::{DefSubclassProc, SetWindowSubclass},
                WindowsAndMessaging::{RegisterWindowMessageW, WM_NCDESTROY},
            },
        },
    };
    thread_local! {
        static NOTICE:Cell<u32>=const{Cell::new(0)};
        static OWNER:RefCell<Option<AppHandle>>=const{RefCell::new(None)};
    }
    pub fn watch(icon: &tauri::tray::TrayIcon) -> R<()> {
        let handle = icon.app_handle().clone();
        icon.with_inner_tray_icon(move |inner| {
            // SAFETY: called on the UI thread with the tray object's own HWND.
            unsafe {
                let id = RegisterWindowMessageW(w!("TaskbarCreated"));
                if id == 0 || SetWindowSubclass(inner.window_handle(), Some(on_notice), 7, 0) == 0 {
                    return Err("trayFailed");
                }
                NOTICE.set(id);
                OWNER.with(|s| *s.borrow_mut() = Some(handle));
            }
            Ok(())
        })
        .map_err(|_| "trayFailed")?
    }
    unsafe extern "system" fn on_notice(
        hwnd: HWND,
        msg: u32,
        w: usize,
        l: isize,
        _: usize,
        _: usize,
    ) -> isize {
        if msg == WM_NCDESTROY {
            OWNER.with(|s| {
                s.take();
            });
        } else if msg != 0 && msg == NOTICE.get() {
            OWNER.with(|s| {
                if let Some(handle) = s.borrow().as_ref() {
                    verify(handle)
                }
            });
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
    pub fn verify(app: &AppHandle) {
        if !active(app) {
            return;
        }
        let rt = app.state::<Runtime>();
        let Ok(mut task) = rt.tray_check.lock() else {
            return;
        };
        if let Some(old) = task.take() {
            old.abort();
        }
        let handle = app.clone();
        *task = Some(tauri::async_runtime::spawn(async move {
            for delay in [750, 1750, 3000] {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                if !active(&handle) || available(&handle) {
                    return;
                }
            }
            let app = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                if !active(&app) || available(&app) {
                    return;
                }
                let rt = app.state::<Runtime>();
                rt.active.store(false, Release);
                if let Some(icon) = app.tray_by_id(TRAY) {
                    let _ = icon.set_visible(false);
                }
                if let Ok(mut error) = rt.error.lock() {
                    *error = Some("trayFailed");
                }
                wake(&app, true);
            });
        }));
    }
    fn available(app: &AppHandle) -> bool {
        app.tray_by_id(TRAY)
            .is_some_and(|icon| matches!(icon.rect(), Ok(Some(_))))
    }
}
fn tray(app: &AppHandle, on: bool) -> R<()> {
    let rt = app.state::<Runtime>();
    if rt.active.load(Acquire) == on {
        return Ok(());
    }
    if let Some(icon) = app.tray_by_id(TRAY) {
        icon.set_visible(on).map_err(|_| "trayFailed")?;
    } else if on {
        install(app).map_err(|_| "trayFailed")?;
    }
    if on {
        let icon = app.tray_by_id(TRAY).ok_or("trayFailed")?;
        if let Err(e) = taskbar::watch(&icon) {
            let _ = icon.set_visible(false);
            return Err(e);
        }
    }
    rt.active.store(on, Release);
    if on {
        taskbar::verify(app);
    }
    captions(app);
    Ok(())
}
fn install(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::new(app)?;
    let mut items = vec![];
    for (id, _, label) in LABELS {
        if id == "quit" {
            menu.append(&PredefinedMenuItem::separator(app)?)?;
        }
        let entry = MenuItem::with_id(app, id, label, true, None::<&str>)?;
        menu.append(&entry)?;
        items.push(entry);
    }
    let icon = app
        .default_window_icon()
        .ok_or_else(|| std::io::Error::other("Missing icon"))?;
    TrayIconBuilder::with_id(TRAY)
        .icon(icon.clone())
        .tooltip("QuickFind")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|a, e| act(a, e.id().as_ref()))
        .on_tray_icon_event(|t, e| {
            if matches!(
                e,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                wake(t.app_handle(), false)
            }
        })
        .build(app)?;
    app.manage(Items(items));
    Ok(())
}
pub fn captions(app: &AppHandle) {
    let Some(entries) = app.try_state::<Items>() else {
        return;
    };
    let zh = app.state::<Runtime>().zh.load(Acquire);
    let (watch, paused) = app
        .state::<Shared>()
        .lock()
        .map(|s| (s.watching && !s.checking, s.paused))
        .unwrap_or_default();
    for (entry, (id, cn, en)) in entries.0.iter().zip(LABELS) {
        let label = if id == "pause" {
            let _ = entry.set_enabled(watch || paused);
            if paused {
                ("恢复并核对索引", "Resume and Recheck")
            } else {
                (cn, en)
            }
        } else {
            (cn, en)
        };
        let _ = entry.set_text(if zh { label.0 } else { label.1 });
    }
}
fn pause(app: &AppHandle) -> R<()> {
    let shared = app.state::<Shared>();
    let mut s = shared.lock()?;
    if s.paused {
        drop(s);
        app.state::<Runtime>().resume.store(true, Release);
        wake(app, false);
        return Ok(());
    }
    if !s.watching || s.checking {
        return Err("watch");
    }
    s.watching = false;
    s.paused = true;
    s.watch = None;
    let update = state(&s)?;
    drop(s);
    shared.join_sync();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.eval(format!("window.quickUpdate?.({})", json!(update)));
    }
    captions(app);
    Ok(())
}
fn quit(app: &AppHandle) {
    let rt = app.state::<Runtime>();
    if rt.shutdown.swap(true, AcqRel) {
        return;
    }
    cancel(rt.inner());
    entry::dismiss();
    rt.active.store(false, Release);
    let _ = app.state::<Keys>().set(app, false);
    let db = app.state::<Shared>();
    db.current.fetch_add(1, AcqRel);
    if let Ok(mut s) = db.lock() {
        *s = Default::default();
    }
    db.join_sync();
    app.remove_tray_by_id(TRAY);
    app.exit(0)
}
pub fn active(app: &AppHandle) -> bool {
    app.try_state::<Runtime>()
        .is_some_and(|rt| rt.active.load(Acquire) && !rt.shutdown.load(Acquire))
}
pub fn setup(app: &tauri::App, login: bool) -> R<()> {
    let rt = Runtime::default();
    rt.first.store(true, Release);
    rt.hidden.store(login, Release);
    let config = location().and_then(|file| read(&file));
    let prefs = config.unwrap_or_default();
    app.manage(rt);
    let rt = app.state::<Runtime>();
    *rt.prefs.lock().map_err(|_| ERR)? = prefs;
    if config.is_err() {
        rt.damaged.store(true, Release);
        *rt.error.lock().map_err(|_| ERR)? = Some(ERR)
    }
    if prefs.background && tray(app.handle(), true).is_err() {
        *rt.error.lock().map_err(|_| ERR)? = Some("trayFailed");
        rt.hidden.store(false, Release);
        if login {
            return Err("trayFailed");
        }
    }
    if prefs.remember_key && app.state::<Keys>().set(app.handle(), true).is_err() {
        *rt.error.lock().map_err(|_| ERR)? = Some("conflict")
    }
    Ok(())
}
fn info(app: &AppHandle) -> R<Value> {
    let rt = app.state::<Runtime>();
    let prefs = *rt.prefs.lock().map_err(|_| ERR)?;
    let registration = login::status();
    let (login, blocked) = registration.unwrap_or_default();
    let error = if rt.damaged.load(Acquire) {
        Some("configError")
    } else {
        rt.error.lock().map_err(|_| ERR)?.take()
    };
    Ok(
        json!({"background":active(app),"remember":prefs.remember_key,
 "shortcut":app.state::<Keys>().active(),"login":login,"blocked":blocked,
 "loginError":registration.err(),"error":error}),
    )
}
#[tauri::command]
pub fn behavior(window: WebviewWindow, action: String, on: bool, zh: bool) -> R<Value> {
    if window.label() != "main" {
        return Err("error");
    }
    let app = window.app_handle();
    let rt = app.state::<Runtime>();
    if rt.zh.swap(zh, AcqRel) != zh {
        captions(app);
    }
    if rt.damaged.load(Acquire) && matches!(action.as_str(), "remember" | "background") {
        return Err("configError");
    }
    let keys = app.state::<Keys>();
    match action.as_str() {
        "read" => {}
        "background" => {
            if !on && login::status().is_ok_and(|(set, _)| set) {
                return Err("disableLogin");
            }
            let before = rt.active.load(Acquire);
            let file = location()?;
            let mut prefs = rt.prefs.lock().map_err(|_| ERR)?;
            let next = Preferences {
                background: on,
                ..*prefs
            };
            tray(app, on)?;
            if write(&file, next).is_err() {
                let _ = tray(app, before);
                return Err(ERR);
            }
            *prefs = next;
        }
        "shortcut" => {
            let mut prefs = rt.prefs.lock().map_err(|_| ERR)?;
            let before = keys.active();
            keys.set(app, on)?;
            if !on && prefs.remember_key {
                let next = Preferences {
                    remember_key: false,
                    ..*prefs
                };
                if location().and_then(|p| write(&p, next)).is_err() {
                    let _ = keys.set(app, before);
                    return Err(ERR);
                }
                *prefs = next;
            }
        }
        "remember" => {
            if on && !keys.active() {
                return Err("conflict");
            }
            let mut prefs = rt.prefs.lock().map_err(|_| ERR)?;
            let next = Preferences {
                remember_key: on,
                ..*prefs
            };
            write(&location()?, next)?;
            *prefs = next;
        }
        "login" => {
            if on && !active(app) {
                return Err("needTray");
            }
            login::change(on)?;
        }
        "pause" => pause(app)?,
        _ => return Err("error"),
    }
    info(app)
}
// The last query lives only in this process. It is never written to a snapshot.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Draft {
    text: String,
    ext: String,
    kind: String,
    mode: String,
    #[serde(default)]
    start: u32,
    #[serde(default)]
    end: u32,
}
fn valid_draft(draft: &Draft) -> bool {
    let text_units = draft.text.encode_utf16().count();
    draft.text.len() <= 880
        && draft.ext.len() <= 96
        && draft.mode.len() <= 16
        && draft.kind.len() <= 24
        && draft.start <= draft.end
        && usize::try_from(draft.end)
            .ok()
            .is_some_and(|end| end <= text_units)
}

#[tauri::command]
pub fn preserve(window: WebviewWindow, draft: Draft) -> R<()> {
    if window.label() != "main" || !valid_draft(&draft) {
        return Err(ERR);
    }
    let rt = window.state::<Runtime>();
    *rt.last.lock().map_err(|_| ERR)? = Some(json!(draft));
    Ok(())
}
#[tauri::command]
pub fn attach(window: WebviewWindow, zh: bool) -> R<Value> {
    if window.label() != "main" {
        return Err(ERR);
    }
    let app = window.app_handle();
    let rt = app.state::<Runtime>();
    rt.zh.store(zh, Release);
    let db = app.state::<Shared>();
    let scope = state(&*db.lock()?).ok();
    let seq = db.current.load(Acquire);
    captions(app);
    let last = rt.last.lock().map_err(|_| ERR)?.take();
    Ok(
        json!({"scope":scope,"seq":seq,"first":rt.first.swap(false,AcqRel),"last":last,"options":info(app)?}),
    )
}
#[tauri::command]
pub fn ready(window: WebviewWindow) -> R<()> {
    if window.label() != "main" {
        return Err(ERR);
    }
    let handle = window.app_handle().clone();
    window
        .clone()
        .run_on_main_thread(move || {
            let rt = handle.state::<Runtime>();
            rt.initialized.store(true, Release);
            rt.creating.store(false, Release);
            if rt.hidden.load(Acquire) {
                if active(&handle) {
                    schedule(&window);
                }
            } else {
                present(&handle, &window);
            }
        })
        .map_err(|_| ERR)
}
fn present(app: &AppHandle, window: &WebviewWindow) {
    let rt = app.state::<Runtime>();
    if rt.shutdown.load(Acquire) || rt.hidden.load(Acquire) {
        return;
    }
    let edit = match entry::input() {
        entry::State::None => None,
        entry::State::Ready(input) => Some(input),
        entry::State::Cancel => {
            entry::dismiss();
            if active(app) {
                rt.hidden.store(true, Release);
                rt.pending_prefs.store(false, Release);
                let _ = window.eval("window.saveForTray?.()");
                schedule(window);
                return;
            }
            None
        }
        entry::State::Composing => {
            // Defer handoff only while a native IME candidate is active.
            if !rt.in_handoff.swap(true, AcqRel) {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(32)).await;
                    let a = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        a.state::<Runtime>().in_handoff.store(false, Release);
                        if let Some(view) = a.get_webview_window("main") {
                            present(&a, &view)
                        }
                    });
                });
            }
            return;
        }
    };
    let settings = rt.pending_prefs.swap(false, AcqRel);
    let resume = rt.resume.swap(false, AcqRel);
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.eval(format!(
        "window.wakeSearch?.({settings},{resume},{})",
        json!(edit)
    ));
    entry::dismiss();
}
pub fn shortcut(app: &AppHandle) {
    let rt = app.state::<Runtime>();
    if active(app)
        && rt.hidden.load(Acquire)
        && !rt.discarding.load(Acquire)
        && app.get_webview_window("main").is_none()
        && app
            .state::<Shared>()
            .lock()
            .is_ok_and(|s| s.active.is_some())
    {
        let text = rt
            .last
            .lock()
            .ok()
            .and_then(|d| d.as_ref()?.get("text")?.as_str().map(str::to_owned))
            .unwrap_or_default();
        entry::open(rt.zh.load(Acquire), &text);
    }
    wake(app, false);
}
pub fn wake(app: &AppHandle, settings: bool) {
    let rt = app.state::<Runtime>();
    if rt.shutdown.load(Acquire) {
        return;
    }
    cancel(rt.inner());
    rt.hidden.store(false, Release);
    if settings {
        rt.pending_prefs.store(true, Release);
    }
    if rt.discarding.load(Acquire) {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        if rt.initialized.load(Acquire) {
            present(app, &w);
        }
    } else {
        let Some(config) = app.config().app.windows.first() else {
            return;
        };
        if rt.creating.swap(true, AcqRel) {
            return;
        }
        let result = tauri::WebviewWindowBuilder::from_config(app, config)
            .and_then(|b| b.visible(false).focused(false).build());
        if result.is_err() {
            let _ = app.state::<Keys>().set(app, false);
            quit(app);
        }
    }
}
pub fn close(window: &tauri::Window) -> bool {
    let app = window.app_handle();
    if !active(app) {
        if let Some(rt) = app.try_state::<Runtime>() {
            rt.shutdown.store(true, Release);
            cancel(rt.inner());
            let _ = app.state::<Keys>().set(app, false);
            let db = app.state::<Shared>();
            db.current.fetch_add(1, AcqRel);
            if let Ok(mut s) = db.lock() {
                *s = Default::default();
            };
            db.join_sync();
        }
        return false;
    }
    let Some(w) = app.get_webview_window("main") else {
        return false;
    };
    if w.hide().is_err() {
        return false;
    }
    let _ = w.eval("window.saveForTray?.()");
    app.state::<Runtime>().hidden.store(true, Release);
    taskbar::verify(app);
    schedule(&w);
    true
}
pub fn forget(app: &AppHandle) {
    if let Ok(mut last) = app.state::<Runtime>().last.lock() {
        *last = None;
    }
    captions(app);
}
pub fn destroyed(app: &AppHandle) {
    let Some(rt) = app.try_state::<Runtime>() else {
        return;
    };
    if rt.discarding.swap(false, AcqRel) && !rt.hidden.load(Acquire) && !rt.shutdown.load(Acquire) {
        // Wait for Tauri to release the old label before rebuilding the view.
        let h = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1)).await;
            let a = h.clone();
            let _ = h.run_on_main_thread(move || {
                if !a.state::<Runtime>().shutdown.load(Acquire) {
                    wake(&a, false)
                }
            });
        });
    }
}
fn cancel(rt: &Runtime) {
    rt.idle.fetch_add(1, AcqRel);
    if let Ok(mut timer) = rt.timer.lock() {
        if let Some(old) = timer.take() {
            old.abort()
        }
    }
}
fn schedule(w: &WebviewWindow) {
    let app = w.app_handle().clone();
    let id = app.state::<Runtime>().idle.fetch_add(1, AcqRel) + 1;
    // Reuse the view for quick reopens. Once idle, release all WebView2 controllers.
    let rt = w.state::<Runtime>();
    let Ok(mut timer) = rt.timer.lock() else {
        return;
    };
    if let Some(previous) = timer.take() {
        previous.abort();
    }
    *timer = Some(tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(10)).await;
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let rt = handle.state::<Runtime>();
            if !active(&handle) || rt.idle.load(Acquire) != id || !rt.hidden.load(Acquire) {
                return;
            }
            if let Some(w) = handle.get_webview_window("main") {
                if handle.state::<Shared>().loading.load(Acquire) != 0 {
                    schedule(&w);
                    return;
                }
                if matches!(w.is_visible(), Ok(false)) {
                    rt.discarding.store(true, Release);
                    rt.initialized.store(false, Release);
                    if w.destroy().is_err() {
                        rt.discarding.store(false, Release);
                        rt.initialized.store(true, Release);
                        schedule(&w);
                    }
                }
            }
        });
    }));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draft_selection_is_bounded_in_utf16_units() {
        let mut draft = Draft {
            text: "字𠀀x".into(),
            ext: String::new(),
            kind: "all".into(),
            mode: "literal".into(),
            start: 1,
            end: 3,
        };
        assert!(valid_draft(&draft));
        draft.end = 4;
        assert!(valid_draft(&draft));
        draft.end = 5;
        assert!(!valid_draft(&draft));
        draft.start = 5;
        assert!(!valid_draft(&draft));
    }

    #[test]
    fn old_draft_without_selection_defaults_to_zero() {
        let draft: Draft =
            serde_json::from_str(r#"{"text":"abc","ext":"","kind":"all","mode":"literal"}"#)
                .unwrap();
        assert_eq!((draft.start, draft.end), (0, 0));
        assert!(valid_draft(&draft));
    }

    #[test]
    fn independent_preferences_and_no_implicit_enrollment() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        assert_eq!(read(&path), Ok(Preferences::default()));
        for background in [true, false] {
            for remember_key in [true, false] {
                let state = Preferences {
                    background,
                    remember_key,
                };
                write(&path, state).unwrap();
                assert_eq!(read(&path), Ok(state));
            }
        }
        fs::write(&path, "true").unwrap();
        assert!(read(&path).is_err());
        assert!(write(&path.join("invalid"), Preferences::default()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "true");
    }
}
