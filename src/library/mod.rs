//! A directory path is stored once. Each search key contains a short parent ID and a leaf.
use crate::{acceptable, hold, local, R};
use quickfind_ranking::{Ranker, COMMON};
use quickfind_search::{Index, Kind, Mode, Query};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
pub mod actions;
#[cfg(windows)]
pub mod events;
pub mod storage;
mod syntax;
// A single volume may contain millions of names. Report partial coverage at these limits.
const LIMIT: usize = 4_000_000;
const NAME_BYTES: usize = 160 * 1024 * 1024;
const DIR_LIMIT: usize = 750_000;
const DIR_BYTES: usize = 96 * 1024 * 1024;
pub const PAGE: usize = 40;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Root {
    pub path: PathBuf,
    identity: [u64; 2],
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Stats {
    pub files: usize,
    pub folders: usize,
    pub skipped: usize,
    pub limited: bool,
    pub aliases: usize,
}
#[derive(Serialize, Debug)]
pub struct Page {
    pub rows: Vec<String>,
    pub folders: Vec<bool>,
    pub total: usize,
}
#[cfg(windows)]
pub fn volumes() -> Vec<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    // Only local fixed drives. A mount is rechecked when the user confirms it.
    let bits = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|b| {
            let drive = [*b as u16, 58, 92, 0];
            bits & (1u32 << (*b - b'A')) != 0 && unsafe { GetDriveTypeW(drive.as_ptr()) } == 3
        })
        .map(|b| format!("{}:\\", char::from(b)))
        .collect()
}
#[cfg(not(windows))]
pub fn volumes() -> Vec<String> {
    vec![]
}
fn component(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name.contains('/')
        && (cfg!(unix) || (!name.ends_with([' ', '.']) && !name.contains(['\\', ':'])))
        && !name.chars().any(char::is_control)
}
fn display_path(path: &str) -> String {
    if cfg!(unix) {
        path.to_owned()
    } else {
        path.replace('\\', "/")
    }
}
fn valid_relative(p: &Path) -> bool {
    !p.is_absolute() && p.components().all(|part|matches!(part,std::path::Component::Normal(n) if n.to_str().is_some_and(component)))
}
fn chain(path: &Path) -> R<Vec<crate::Guard>> {
    if !path.is_absolute() || !local(path) || path.to_str().is_none() {
        return Err("scope");
    }
    path.ancestors()
        .filter(|p| p.parent().is_some())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(hold)
        .collect()
}
#[cfg(windows)]
fn identity(path: &Path) -> R<[u64; 2]> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    let f = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| "access")?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: valid directory handle, writable result storage.
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0 {
        return Err("access");
    }
    Ok([
        info.dwVolumeSerialNumber as u64,
        ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
    ])
}
#[cfg(unix)]
fn identity(p: &Path) -> R<[u64; 2]> {
    use std::os::unix::fs::MetadataExt;
    let m = fs::metadata(p).map_err(|_| "access")?;
    Ok([m.dev(), m.ino()])
}
impl Root {
    pub fn grant(path: PathBuf) -> R<Self> {
        // On Unix a trailing slash or "/." makes lstat follow a final symlink.
        // Strip redundant separators before checking, without resolving links.
        #[cfg(unix)]
        let path = {
            if path.components().any(|c| match c {
                std::path::Component::RootDir => false,
                std::path::Component::Normal(n) => !n.to_str().is_some_and(component),
                _ => true,
            }) {
                return Err("scope");
            }
            path.components().collect::<PathBuf>()
        };
        let _guards = chain(&path)?;
        if path.parent().is_none() && !volumes().iter().any(|v| Path::new(v) == path) {
            return Err("scope");
        }
        if path.components().any(|p| {
            matches!(
                p,
                std::path::Component::CurDir | std::path::Component::ParentDir
            )
        }) {
            return Err("scope");
        }
        let identity = identity(&path)?;
        Ok(Self { path, identity })
    }
    pub fn validate(&self) -> R<()> {
        if Self::grant(self.path.clone())? != *self {
            return Err("scope");
        }
        Ok(())
    }
}
pub fn validate(roots: &[Root]) -> R<()> {
    if !(1..=26).contains(&roots.len()) {
        return Err("scope");
    }
    for (i, r) in roots.iter().enumerate() {
        r.validate()?;
        if roots[..i]
            .iter()
            .any(|other| r.path.starts_with(&other.path) || other.path.starts_with(&r.path))
        {
            return Err("scope");
        }
    }
    Ok(())
}
#[derive(Default)]
struct Parents {
    by_path: HashMap<Arc<Path>, u32>,
    paths: Vec<Arc<Path>>,
    bytes: usize,
    // Directory notifications can create and remove the same paths many
    // times. Reuse retired IDs so the in-memory parent table stays bounded
    // during a long resident session. Snapshot writing still compacts the
    // live rows independently.
    free: Vec<u32>,
}
impl Parents {
    fn intern(&mut self, path: &Path) -> R<u32> {
        if let Some(id) = self.by_path.get(path) {
            return Ok(*id);
        }
        let id = self.free.pop().map_or(self.paths.len(), |id| id as usize);
        let old_bytes = self.paths.get(id).map_or(0, |old| old.as_os_str().len());
        let bytes = self
            .bytes
            .saturating_sub(old_bytes)
            .saturating_add(path.as_os_str().len());
        if id >= DIR_LIMIT || bytes > DIR_BYTES {
            if id < self.paths.len() {
                self.free.push(id as u32);
            }
            return Err("limit");
        }
        let p = Arc::<Path>::from(path);
        self.bytes = bytes;
        if id == self.paths.len() {
            self.paths.push(p.clone());
        } else {
            self.paths[id] = p.clone();
        }
        self.by_path.insert(p, id as u32);
        Ok(id as u32)
    }
    fn release(&mut self, path: &Path) {
        let Some(id) = self.by_path.remove(path) else {
            return;
        };
        if let Some(old) = self.paths.get(id as usize) {
            self.bytes = self.bytes.saturating_sub(old.as_os_str().len());
        }
        self.free.push(id);
    }
    fn decode<'a>(&self, key: &'a str) -> R<(&Path, &'a str)> {
        let (num, leaf) = key.split_once('/').ok_or("index")?;
        let id = usize::from_str_radix(num, 16).map_err(|_| "index")?;
        if !component(leaf) {
            return Err("index");
        }
        Ok((self.paths.get(id).ok_or("index")?, leaf))
    }
}
#[derive(Default)]
struct Names {
    files: String,
    folders: String,
    stats: Stats,
}
impl Names {
    fn push(&mut self, id: u32, name: &str, folder: bool) -> bool {
        if self.stats.files + self.stats.folders >= LIMIT
            || self.files.len() + self.folders.len() + name.len() + 9 > NAME_BYTES
        {
            self.stats.limited = true;
            return false;
        }
        let out = if folder {
            self.stats.folders += 1;
            &mut self.folders
        } else {
            self.stats.files += 1;
            &mut self.files
        };
        writeln!(out, "{id:05x}/{name}").unwrap();
        true
    }
}
pub struct Library {
    pub roots: Vec<Root>,
    parents: Parents,
    files: Index,
    folders: Index,
    ranker: Ranker,
    pub stats: Stats,
    edits: usize,
}
impl Library {
    fn compile(
        roots: Vec<Root>,
        parents: Parents,
        names: Names,
        stop: &impl Fn() -> bool,
    ) -> R<Self> {
        let Names {
            files,
            folders,
            mut stats,
        } = names;
        if stop() {
            return Err("stale");
        }
        let fi = Index::build_native(&files, true).map_err(|_| "index")?;
        drop(files);
        if stop() {
            return Err("stale");
        }
        let fo = Index::build_native(&folders, true).map_err(|_| "index")?;
        stats.aliases = fi.capped_entries() + fo.capped_entries();
        validate(&roots)?;
        Ok(Self {
            roots,
            parents,
            files: fi,
            folders: fo,
            ranker: Ranker::new(COMMON).map_err(|_| "index")?,
            stats,
            edits: 0,
        })
    }
    pub fn scan(
        roots: Vec<Root>,
        stop: impl Fn() -> bool,
        mut progress: impl FnMut(&Stats),
    ) -> R<Self> {
        validate(&roots)?;
        let mut parents = Parents::default();
        let mut names = Names::default();
        let mut stack = Vec::new();
        for r in roots.iter().rev() {
            stack.push((r.path.clone(), true));
        }
        let mut next = 1000;
        'dirs: while let Some((dir, is_root)) = stack.pop() {
            if stop() {
                return Err("stale");
            }
            let _guards = match chain(&dir) {
                Ok(g) => g,
                Err(e) if is_root => return Err(e),
                Err(_) => {
                    names.stats.skipped += 1;
                    continue;
                }
            };
            let entries = match fs::read_dir(&dir) {
                Ok(v) => v,
                Err(_) if is_root => return Err("access"),
                Err(_) => {
                    names.stats.skipped += 1;
                    continue;
                }
            };
            let Ok(id) = parents.intern(&dir) else {
                names.stats.limited = true;
                break;
            };
            let mut seen = std::collections::HashSet::new();
            for item in entries {
                if stop() {
                    return Err("stale");
                }
                let Some((name, meta, path)) = item.ok().and_then(|e| {
                    Some((
                        e.file_name().into_string().ok()?,
                        e.metadata().ok()?,
                        e.path(),
                    ))
                }) else {
                    names.stats.skipped += 1;
                    continue;
                };
                if !component(&name)
                    || !acceptable(&meta)
                    || !seen.insert(if cfg!(unix) {
                        name.clone()
                    } else {
                        name.to_lowercase()
                    })
                {
                    names.stats.skipped += 1;
                    continue;
                }
                if !names.push(id, &name, meta.is_dir()) {
                    break 'dirs;
                }
                if meta.is_dir() {
                    if path.components().count() > 100
                        || stack.len() + parents.paths.len() >= DIR_LIMIT
                    {
                        names.stats.limited = true;
                        continue;
                    }
                    stack.push((path, false));
                }
                if names.stats.files + names.stats.folders >= next {
                    progress(&names.stats);
                    next += 1000;
                }
            }
        }
        progress(&names.stats);
        Self::compile(roots, parents, names, &stop)
    }
    pub fn search(
        &self,
        text: String,
        mode: Mode,
        filter: (String, Kind),
        start: usize,
        mut stale: impl FnMut() -> bool,
    ) -> R<Page> {
        let parsed = syntax::Plan::parse(&text, mode, filter)?;
        let mut cached = parsed.path_cache(self.parents.paths.len());
        let mut page = Page {
            rows: Vec::new(),
            folders: Vec::new(),
            total: 0,
        };
        for (index, folder) in [(&self.files, false), (&self.folders, true)] {
            let Some(q) = parsed.query(folder) else {
                continue;
            };
            let mut accept = |key: &str, leaf: &str, aliases: &str| {
                parsed.accepts(&self.parents, &mut cached, key, leaf, aliases, folder)
            };
            let remaining = PAGE.saturating_sub(page.rows.len());
            let result = self
                .ranker
                .page_filtered(
                    index,
                    &q,
                    start.saturating_sub(page.total),
                    remaining.max(1),
                    &mut stale,
                    if parsed.needs_filter() {
                        Some(quickfind_search::HitFilter {
                            accept: &mut accept,
                            require_alias: parsed.require_alias,
                        })
                    } else {
                        None
                    },
                )
                .map_err(|_| "term")?
                .ok_or("stale")?;
            page.total += result.total;
            for row in result.paths.into_iter().take(remaining) {
                let (dir, leaf) = self.parents.decode(row)?;
                let path = dir.join(leaf);
                page.rows.push(display_path(path.to_str().ok_or("index")?));
                page.folders.push(folder);
            }
        }
        Ok(page)
    }
    pub fn verify(&self, display: &str, folder: bool) -> R<PathBuf> {
        let p = PathBuf::from(display);
        let root = self
            .roots
            .iter()
            .find(|r| p.starts_with(&r.path))
            .ok_or("gone")?;
        root.validate()?;
        let relative = p.strip_prefix(&root.path).map_err(|_| "gone")?;
        if relative.as_os_str().is_empty() || !valid_relative(relative) {
            return Err("gone");
        }
        let full = root.path.join(relative.components().collect::<PathBuf>());
        let _g = chain(full.parent().ok_or("gone")?)?;
        let meta = fs::symlink_metadata(&full).map_err(|_| "gone")?;
        if !acceptable(&meta) || folder != meta.is_dir() {
            return Err("gone");
        }
        Ok(full)
    }
}

impl Library {
    fn remove_directory(&mut self, root: PathBuf) -> R<()> {
        let mut queue = vec![root];
        while let Some(dir) = queue.pop() {
            let Some(&id) = self.parents.by_path.get(dir.as_path()) else {
                continue;
            };
            let prefix = format!("{id:05x}");
            for key in self.files.children(&prefix) {
                self.files.change(Some(&key), None).map_err(|_| "index")?;
                self.stats.files -= 1;
                self.edits += 1;
            }
            for key in self.folders.children(&prefix) {
                self.folders.change(Some(&key), None).map_err(|_| "index")?;
                self.stats.folders -= 1;
                queue.push(dir.join(self.parents.decode(&key)?.1));
                self.edits += 1;
            }
            self.parents.release(&dir);
        }
        Ok(())
    }
    /// Names from a notification only identify the affected entry. Verify the
    /// current root, directory chain and actual filesystem state before adding.
    pub fn reconcile(&mut self, root: usize, relative: &Path) -> R<bool> {
        if relative.as_os_str().is_empty() || !valid_relative(relative) {
            return Err("scope");
        }
        let r = self.roots.get(root).ok_or("scope")?;
        r.validate()?;
        let mut work = vec![r.path.join(relative)];
        let before = self.edits;
        while let Some(path) = work.pop() {
            if self.edits > 32000 || self.stats.files + self.stats.folders >= LIMIT {
                return Err("limit");
            }
            let dir = path.parent().ok_or("scope")?;
            let Some(&id) = self.parents.by_path.get(dir) else {
                continue;
            };
            let leaf = path.file_name().and_then(|n| n.to_str()).ok_or("scope")?;
            if !component(leaf) {
                continue;
            }
            let key = format!("{id:05x}/{leaf}");
            let has_file = self.files.contains_path(&key);
            let has_dir = self.folders.contains_path(&key);
            let _g = match chain(dir) {
                Ok(g) => g,
                Err(_) if !has_file && !has_dir => continue,
                Err(_) => return Err("scope"),
            };
            let meta = fs::symlink_metadata(&path).ok().filter(acceptable);
            let add_file = meta.as_ref().is_some_and(fs::Metadata::is_file);
            let add_dir = meta.as_ref().is_some_and(fs::Metadata::is_dir);
            // Attribute-only notifications for unchanged names need no reindex.
            if has_file && add_file && self.files.original_for(&key) == Some(key.as_str()) {
                continue;
            }
            if has_file || add_file {
                self.files
                    .change(has_file.then_some(&key), add_file.then_some(&key))
                    .map_err(|_| "index")?;
                self.stats.files = self.stats.files + usize::from(add_file) - usize::from(has_file);
                self.edits += 1;
            }
            if has_dir || add_dir {
                if has_dir {
                    let old = self.folders.original_for(&key).ok_or("index")?;
                    self.remove_directory(dir.join(self.parents.decode(old)?.1))?;
                }
                self.folders
                    .change(has_dir.then_some(&key), add_dir.then_some(&key))
                    .map_err(|_| "index")?;
                self.stats.folders =
                    self.stats.folders + usize::from(add_dir) - usize::from(has_dir);
                self.edits += 1;
            }
            if add_dir && path.components().count() <= 100 {
                let Ok(_child) = hold(&path) else { continue };
                let Ok(entries) = fs::read_dir(&path) else {
                    continue;
                };
                self.parents.intern(&path)?;
                for entry in entries.flatten() {
                    if work.len() > 16000 {
                        return Err("limit");
                    }
                    if entry.file_name().to_str().is_some_and(component) {
                        work.push(entry.path());
                    }
                }
            }
        }
        self.stats.aliases = self.files.capped_entries() + self.folders.capped_entries();
        Ok(self.edits != before)
    }
}

#[cfg(test)]
mod tests {
    use super::Parents;
    use std::path::Path;

    #[test]
    fn parent_ids_are_reused_after_directory_removal() {
        let mut parents = Parents::default();
        let first = parents.intern(Path::new("/tmp/quickfind-parent")).unwrap();
        let count = parents.paths.len();
        let bytes = parents.bytes;
        parents.release(Path::new("/tmp/quickfind-parent"));
        assert_eq!(parents.by_path.len(), 0);
        assert_eq!(parents.free, vec![first]);
        assert_eq!(parents.bytes, 0);

        let second = parents
            .intern(Path::new("/tmp/quickfind-parent-new"))
            .unwrap();
        assert_eq!(second, first);
        assert_eq!(parents.paths.len(), count);
        assert!(parents.bytes <= bytes + "/tmp/quickfind-parent-new".len());
        assert_eq!(
            parents.decode("00000/child").unwrap().0,
            Path::new("/tmp/quickfind-parent-new")
        );
    }
}
