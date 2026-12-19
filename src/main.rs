#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod hotkey;
mod instance;
mod shell;
use quickfind::library::actions::{Action, Results, Selection};
use quickfind::{
    library::{self, storage::Storage, Library, Root, Stats},
    R,
};
use quickfind_search::{Kind, Mode};

use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, RwLock,
    },
    time::{Duration, Instant},
};
use tauri::WebviewWindow;
type Shared = Arc<App>;
type Catalog = Arc<RwLock<Library>>;

#[derive(Default)]
struct Session {
    active: Option<Catalog>,
    generation: u64,
    last_page: Option<Selection>,
    #[cfg(windows)]
    watch: Option<library::events::Subscription>,
    saved: bool,
    checking: bool,
    watching: bool,
}
#[derive(Default)]
struct App {
    session: Mutex<Session>,
    current: AtomicU64,
    build: Mutex<()>,
}
impl App {
    fn lock(&self) -> R<std::sync::MutexGuard<'_, Session>> {
        self.session.lock().map_err(|_| "error")
    }
    fn stale(&self, n: u64) -> bool {
        self.current.load(Ordering::Acquire) != n
    }
    fn stopped(&self, gen: u64) -> bool {
        self.lock().map_or(true, |s| s.generation != gen)
    }
    fn begin(&self, n: u64) -> R<()> {
        if n <= self.current.fetch_max(n, Ordering::AcqRel) {
            return Err("stale");
        }
        Ok(())
    }
}
#[derive(serde::Serialize, Clone)]
struct Scope {
    folder: String,
    generation: u64,
    stats: Stats,
    saved: bool,
    checking: bool,
    watching: bool,
}
fn state(s: &Session) -> R<Scope> {
    let db = s
        .active
        .as_ref()
        .ok_or("scope")?
        .read()
        .map_err(|_| "error")?;
    let label = db
        .roots
        .iter()
        .map(|r| r.path.display().to_string())
        .collect::<Vec<_>>()
        .join(" · ");
    Ok(Scope {
        folder: label,
        generation: s.generation,
        stats: db.stats.clone(),
        saved: s.saved,
        checking: s.checking,
        watching: s.watching,
    })
}
fn publish(w: &WebviewWindow, app: &App, gen: u64) -> R<()> {
    let scope = {
        let s = app.lock()?;
        if s.generation != gen {
            return Err("stale");
        }
        state(&s)?
    };
    let _ = w.eval(format!(
        "window.quickUpdate?.({})",
        serde_json::json!(scope)
    ));
    Ok(())
}
fn scan(app: &App, window: &WebviewWindow, gen: u64, roots: Vec<Root>) -> R<Library> {
    let mut last = Instant::now();
    Library::scan(
        roots,
        || app.stopped(gen),
        |stats| {
            if last.elapsed() >= Duration::from_millis(250) {
                let _ = window.eval(format!(
                    "window.quickProgress?.({gen},{},{})",
                    stats.files, stats.folders
                ));
                last = Instant::now();
            }
        },
    )
}
fn refresh(app: &Shared, w: &WebviewWindow, gen: u64) -> R<()> {
    let roots = {
        let mut s = app.lock()?;
        if s.generation != gen {
            return Err("stale");
        }
        s.checking = true;
        let db = s
            .active
            .as_ref()
            .ok_or("stale")?
            .read()
            .map_err(|_| "error")?;
        db.roots.clone()
    };
    publish(w, app, gen)?;
    let _build = app.build.lock().map_err(|_| "error")?;
    let db = scan(app, w, gen, roots)?;
    let save = {
        let s = app.lock()?;
        s.generation == gen && s.saved
    };
    let file = if save {
        Some(Storage::user()?.prepare(&db, || app.stopped(gen))?)
    } else {
        None
    };
    {
        let mut s = app.lock()?;
        if s.generation != gen {
            return Err("stale");
        }
        if let Some(temp) = file {
            Storage::user()?.publish(temp)?;
        }
        s.active = Some(Arc::new(RwLock::new(db)));
        s.checking = false;
        s.last_page = None;
    }
    publish(w, app, gen)
}
#[cfg(windows)]
fn consume(app: &Shared, w: &WebviewWindow, gen: u64, feed: library::events::Feed) -> R<()> {
    let mut losses = 0;
    while feed.wait() {
        if app.stopped(gen) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(85));
        let batch = feed.take();
        let mut rebuild = batch.is_none();
        let paths = batch.unwrap_or_default();
        if !rebuild && paths.is_empty() {
            continue;
        }
        let db = {
            let s = app.lock()?;
            if s.generation != gen {
                return Ok(());
            }
            s.active.clone().ok_or("scope")?
        };
        let mut changed = false;
        if !rebuild {
            for group in paths.chunks(32) {
                if app.stopped(gen) {
                    return Ok(());
                }
                let mut lib = db.write().map_err(|_| "error")?;
                for (root, path) in group {
                    match lib.reconcile(*root, path) {
                        Ok(b) => changed |= b,
                        Err(_) => {
                            rebuild = true;
                            break;
                        }
                    }
                }
                if rebuild {
                    break;
                }
            }
        }
        drop(db);
        if rebuild {
            losses += 1;
            if losses > 2 {
                return Err("watch");
            }
            refresh(app, w, gen)?;
        } else if changed {
            losses = 0;
            publish(w, app, gen)?;
        }
    }
    Err("watch")
}
#[tauri::command]
fn volumes() -> Vec<String> {
    library::volumes()
}
#[tauri::command]
async fn load(
    window: WebviewWindow,
    app: tauri::State<'_, Shared>,
    request: u64,
    pick: bool,
    disks: Option<Vec<String>>,
    remember: Option<bool>,
    restore: Option<bool>,
) -> R<Option<Scope>> {
    let app = Arc::clone(app.inner());
    app.begin(request)?;
    let owner = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let store = Storage::user()?;
        let cached = if restore == Some(true) {
            match store.restore(|| app.stale(request))? {
                Some(db) => Some(db),
                None => return Ok(None),
            }
        } else {
            None
        };
        let disks_selected = disks.is_some();
        let (roots, save) = if let Some(db) = &cached {
            (db.roots.clone(), true)
        } else if let Some(disks) = disks {
            let allowed = library::volumes();
            if disks.is_empty() || disks.len() > 26 || !disks.iter().all(|d| allowed.contains(d)) {
                return Err("scope");
            }
            (
                disks
                    .into_iter()
                    .map(|p| Root::grant(p.into()))
                    .collect::<R<Vec<_>>>()?,
                remember.unwrap_or(false),
            )
        } else if pick {
            let root = rfd::FileDialog::new().pick_folder().ok_or("cancel")?;
            if root.parent().is_none() {
                return Err("scope");
            }
            (vec![Root::grant(root)?], remember.unwrap_or(false))
        } else {
            let s = app.lock()?;
            let db = s
                .active
                .as_ref()
                .ok_or("scope")?
                .read()
                .map_err(|_| "error")?;
            (db.roots.clone(), s.saved)
        };
        library::validate(&roots)?;
        {
            let mut s = app.lock()?;
            if app.stale(request) {
                return Err("stale");
            }
            if cached.is_none() && (pick || disks_selected || !save) {
                store.clear()?;
            }
            *s = Session {
                generation: request,
                ..Default::default()
            };
        }
        let _build = app.build.lock().map_err(|_| "error")?;
        if app.stopped(request) {
            return Err("stale");
        }
        #[cfg(windows)]
        let watcher = library::events::subscribe(&roots).ok();
        let checking = cached.is_some();
        let db = match cached {
            Some(db) => db,
            None => scan(&app, &window, request, roots)?,
        };
        let file = if save && !checking {
            Some(store.prepare(&db, || app.stopped(request))?)
        } else {
            None
        };
        let scope = {
            let mut s = app.lock()?;
            if s.generation != request {
                return Err("stale");
            }
            if let Some(temp) = file {
                store.publish(temp)?;
            }
            s.active = Some(Arc::new(RwLock::new(db)));
            s.saved = save;
            s.checking = checking;
            #[cfg(windows)]
            {
                s.watching = watcher.is_some();
            }
            state(&s)?
        };
        #[cfg(windows)]
        let feed = if let Some((watch, feed)) = watcher {
            let mut s = app.lock()?;
            if s.generation != request {
                return Err("stale");
            }
            s.watch = Some(watch);
            Some(feed)
        } else {
            None
        };
        drop(_build);
        std::thread::Builder::new()
            .name("quickfind-sync".into())
            .spawn(move || {
                let run = || -> R<()> {
                    if checking {
                        refresh(&app, &window, request)?;
                    }
                    #[cfg(windows)]
                    if let Some(feed) = feed {
                        consume(&app, &window, request, feed)?;
                    }
                    Ok(())
                };
                if let Err(reason) = run() {
                    if let Ok(mut s) = app.lock() {
                        if s.generation != request {
                            return;
                        }
                        s.watching = false;
                        s.checking = false;
                        #[cfg(windows)]
                        {
                            s.watch = None;
                        }
                        if reason != "watch" {
                            s.active = None;
                            s.last_page = None;
                        }
                    }
                    if reason == "watch" {
                        let _ = publish(&window, &app, request);
                    } else {
                        let _ = window.eval(format!("window.quickLost?.({request})"));
                    }
                }
            })
            .map_err(|_| "error")?;
        Ok(Some(scope))
    })
    .await
    .unwrap_or(Err("error"));
    // A rejected picker result must not leave an invisible watcher running.
    if matches!(result,Err(reason) if reason!="cancel" && reason!="stale") {
        if let Ok(mut s) = owner.lock() {
            if !owner.stale(request) {
                *s = Session::default();
            }
        }
    }
    result
}
#[tauri::command]
fn clear(app: tauri::State<'_, Shared>, request: u64, forget: bool, cancel: Option<bool>) -> R<()> {
    app.begin(request)?;
    let mut s = app.lock()?;
    if app.stale(request) {
        return Err("stale");
    }
    s.last_page = None;
    if forget {
        *s = Session::default();
        if cancel != Some(true) {
            Storage::user()?.clear()?;
        }
    }
    Ok(())
}
#[tauri::command]
async fn search(
    app: tauri::State<'_, Shared>,
    request: u64,
    generation: u64,
    text: String,
    mode: Mode,
    filter: (String, Kind),
    start: usize,
) -> R<Results> {
    let app = Arc::clone(app.inner());
    app.begin(request)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (db, checking) = {
            let s = app.lock()?;
            if s.generation != generation {
                return Err("stale");
            }
            (s.active.clone().ok_or("scope")?, s.checking)
        };
        let (mut selection, r) = {
            let lib = db.read().map_err(|_| "error")?;
            library::validate(&lib.roots)?;
            let mut r = lib.search(text, mode, filter, start, || app.stale(request))?;
            if checking {
                for i in (0..r.rows.len()).rev() {
                    if lib.verify(&r.rows[i], r.folders[i]).is_err() {
                        r.rows.remove(i);
                        r.folders.remove(i);
                    }
                }
            }
            Selection::capture(&lib, generation, request, r, || app.stale(request))?
        };
        let mut s = app.lock()?;
        if app.stale(request)
            || s.generation != generation
            || !s.active.as_ref().is_some_and(|v| Arc::ptr_eq(v, &db))
        {
            return Err("stale");
        }
        let r = selection.assign(s.last_page.as_ref(), r);
        s.last_page = Some(selection);
        Ok(r)
    })
    .await
    .map_err(|_| "error")?
}
#[tauri::command]
async fn result_action(
    window: WebviewWindow,
    app: tauri::State<'_, Shared>,
    generation: u64,
    request: u64,
    id: u64,
    action: Action,
) -> R<Option<String>> {
    if window.label() != "main" {
        return Err("gone");
    }
    #[cfg(windows)]
    let owner = window.hwnd().map_err(|_| "shellError")?.0 as isize;
    #[cfg(not(windows))]
    let owner = 0;
    let app = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = {
            let s = app.lock()?;
            if app.stale(request) || s.generation != generation {
                return Err("gone");
            }
            let page = s.last_page.as_ref().ok_or("gone")?;
            let db = s
                .active
                .as_ref()
                .ok_or("scope")?
                .read()
                .map_err(|_| "error")?;
            page.resolve(&db, generation, request, id, action)?
        };
        if app.stale(request) {
            return Err("gone");
        }
        match action {
            Action::CopyPath => Ok(Some(path.to_str().ok_or("gone")?.to_owned())),
            Action::CopyName => Ok(Some(
                path.file_name()
                    .and_then(|v| v.to_str())
                    .ok_or("gone")?
                    .to_owned(),
            )),
            _ => {
                // No session lock is held while the shell can display a dialog.
                std::thread::Builder::new()
                    .name("quickfind-shell".into())
                    .spawn(move || shell::dispatch(owner, &path, action))
                    .map_err(|_| "shellError")?
                    .join()
                    .map_err(|_| "shellError")??;
                Ok(None)
            }
        }
    })
    .await
    .map_err(|_| "error")?
}
#[tauri::command]
fn close_search(window: WebviewWindow) -> R<()> {
    window.close().map_err(|_| "error")
}
fn main() {
    #[cfg(windows)]
    let Some(signal) = instance::acquire().expect("无法创建启动事件 / Cannot create startup event") else {
        return;
    };
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.setup(move |app| {
        instance::listen(app, signal)?;
        Ok(())
    });
    builder
        .manage(Arc::new(App::default()))
        .manage(hotkey::Keys::default())
        .invoke_handler(tauri::generate_handler![
            volumes,
            load,
            clear,
            search,
            result_action,
            close_search,
            hotkey::shortcut
        ])
        .run(tauri::generate_context!())
        .expect("QuickFind 启动失败 / QuickFind could not start");
}
