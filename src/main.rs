#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod hotkey;
use quickfind::{Catalog, Results, Summary, R};
use quickfind_search::{Kind, Mode};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
#[derive(Default)]
struct Session {
    active: Option<Arc<Catalog>>,
    generation: u64,
    last_page: Option<(u64, Vec<String>)>,
}
#[derive(Default)]
struct App {
    session: Mutex<Session>,
    current: AtomicU64,
    // At most one scan or phonetic build runs at once, even on rapid refresh.
    build: Mutex<()>,
}
impl App {
    fn lock(&self) -> R<std::sync::MutexGuard<'_, Session>> {
        self.session.lock().map_err(|_| "error")
    }
    fn stale(&self, n: u64) -> bool {
        self.current.load(Ordering::Acquire) != n
    }
    fn begin(&self, n: u64) -> R<()> {
        if n <= self.current.fetch_max(n, Ordering::AcqRel) {
            return Err("stale");
        }
        Ok(())
    }
}
#[derive(serde::Serialize)]
struct Scope {
    folder: String,
    generation: u64,
    stats: Summary,
}
type Shared = Arc<App>;
#[tauri::command]
async fn load(app: tauri::State<'_, Shared>, request: u64, pick: bool) -> R<Scope> {
    let app = Arc::clone(app.inner());
    app.begin(request)?;
    tauri::async_runtime::spawn_blocking(move || {
        let root = if pick {
            rfd::FileDialog::new().pick_folder().ok_or("cancel")?
        } else {
            let s = app.lock()?;
            s.active.as_ref().ok_or("scope")?.root.clone()
        };
        {
            let mut s = app.lock()?;
            if app.stale(request) {
                return Err("stale");
            }
            *s = Session::default();
        }
        let _build = app.build.lock().map_err(|_| "error")?;
        if app.stale(request) {
            return Err("stale");
        }
        let db = Catalog::scan(root, || app.stale(request))?;
        let scope = Scope {
            folder: db.root.display().to_string(),
            generation: request,
            stats: db.stats,
        };
        let mut s = app.lock()?;
        if app.stale(request) {
            return Err("stale");
        }
        s.active = Some(Arc::new(db));
        s.generation = request;
        Ok(scope)
    })
    .await
    .map_err(|_| "error")?
}
#[tauri::command]
fn clear(app: tauri::State<'_, Shared>, request: u64, forget: bool) -> R<()> {
    app.begin(request)?;
    let mut s = app.lock()?;
    if app.stale(request) {
        return Err("stale");
    }
    s.last_page = None;
    if forget {
        *s = Session::default();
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
        let db = {
            let s = app.lock()?;
            if generation != s.generation {
                return Err("stale");
            }
            s.active.as_ref().ok_or("scope")?.clone()
        };
        let r = db.search(text, mode, filter, start, || app.stale(request))?;
        let mut s = app.lock()?;
        if app.stale(request) || s.generation != generation {
            return Err("stale");
        }
        s.last_page = Some((request, r.rows.clone()));
        Ok(r)
    })
    .await
    .map_err(|_| "error")?
}
#[tauri::command]
fn reveal(app: tauri::State<'_, Shared>, request: u64, slot: usize) -> R<()> {
    let s = app.lock()?;
    let (_, rows) = s
        .last_page
        .as_ref()
        .filter(|(n, _)| *n == request && !app.stale(request))
        .ok_or("gone")?;
    let root = &s.active.as_ref().ok_or("scope")?.root;
    let p: PathBuf = quickfind::verified(root, rows.get(slot).ok_or("gone")?)?;
    #[cfg(windows)]
    {
        let exe =
            PathBuf::from(std::env::var_os("SystemRoot").ok_or("error")?).join("explorer.exe");
        std::process::Command::new(exe)
            .arg("/select,")
            .arg(p)
            .spawn()
            .map_err(|_| "gone")?;
    }
    #[cfg(not(windows))]
    std::process::Command::new("xdg-open")
        .arg(p.parent().ok_or("gone")?)
        .spawn()
        .map_err(|_| "gone")?;
    Ok(())
}
fn main() {
    tauri::Builder::default()
        .manage(Arc::new(App::default()))
        .manage(hotkey::Keys::default())
        .invoke_handler(tauri::generate_handler![
            load,
            clear,
            search,
            reveal,
            hotkey::shortcut
        ])
        .run(tauri::generate_context!())
        .expect("QuickFind 启动失败 / QuickFind could not start");
}
