//! Explicit, in-memory snapshots. This module never opens user files for reading.
use quickfind_ranking::{Ranker, COMMON};
use quickfind_search::{Index, Kind, Mode, Query};
use serde::Serialize;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};
pub type R<T> = Result<T, &'static str>;
const LIMIT: usize = 100_000;
const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_DIRS: usize = 20_000;
pub const PAGE: usize = 40;
#[derive(Clone, Copy, Serialize)]
pub struct Summary {
    pub files: usize,
    pub skipped: usize,
    pub limited: bool,
    pub aliases: usize,
}
pub struct Catalog {
    pub root: PathBuf,
    pub stats: Summary,
    index: Index,
    ranker: Ranker,
}
#[derive(Serialize)]
pub struct Results {
    pub total: usize,
    pub rows: Vec<String>,
}
fn safe_component(p: &Path) -> bool {
    p.components().all(|c| matches!(c, Component::Normal(_)))
}
#[cfg(windows)]
fn local(p: &Path) -> bool {
    use std::path::Prefix;
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    let Some(Component::Prefix(c)) = p.components().next() else {
        return false;
    };
    let Prefix::Disk(letter) = c.kind() else {
        return false;
    };
    let drive = [letter as u16, 58, 92, 0];
    // SAFETY: this is a fixed, NUL-terminated local drive root, never a UNC path.
    matches!(unsafe { GetDriveTypeW(drive.as_ptr()) }, 2 | 3)
}
#[cfg(not(windows))]
fn local(p: &Path) -> bool {
    p.is_absolute()
}
fn acceptable(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::*;
        if m.file_attributes()
            & (FILE_ATTRIBUTE_REPARSE_POINT
                | FILE_ATTRIBUTE_HIDDEN
                | FILE_ATTRIBUTE_SYSTEM
                | FILE_ATTRIBUTE_OFFLINE)
            != 0
        {
            return false;
        }
    }
    !m.file_type().is_symlink() && (m.is_dir() || m.is_file())
}
#[cfg(windows)]
type Guard = fs::File;
#[cfg(not(windows))]
type Guard = ();
#[cfg(windows)]
fn hold(p: &Path) -> R<Guard> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::*;
    let f = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(p)
        .map_err(|_| "access")?;
    let m = f.metadata().map_err(|_| "access")?;
    if !m.is_dir() || !acceptable(&m) {
        return Err("scope");
    }
    Ok(f)
}
#[cfg(not(windows))]
fn hold(p: &Path) -> R<Guard> {
    let m = fs::symlink_metadata(p).map_err(|_| "access")?;
    if m.is_dir() && acceptable(&m) {
        Ok(())
    } else {
        Err("scope")
    }
}
fn lock_chain(p: &Path) -> R<Vec<Guard>> {
    if !p.is_absolute()
        || !local(p)
        || p.parent().is_none()
        || p.components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err("scope");
    }
    p.ancestors()
        .filter(|pt| pt.parent().is_some())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(hold)
        .collect()
}
pub fn verified(root: &Path, relative: &str) -> R<PathBuf> {
    if relative.is_empty()
        || relative.contains(['\\', ':', '\0'])
        || !safe_component(Path::new(relative))
    {
        return Err("gone");
    }
    let path = root.join(relative);
    let _guards = lock_chain(path.parent().ok_or("gone")?)?;
    let meta = fs::symlink_metadata(&path).map_err(|_| "gone")?;
    if !meta.is_file() || !acceptable(&meta) {
        return Err("gone");
    }
    Ok(path)
}
impl Catalog {
    pub fn scan(root: PathBuf, stale: impl Fn() -> bool) -> R<Self> {
        let _guards = lock_chain(&root)?;
        let mut stack = vec![root.clone()];
        let mut folders = 1usize;
        let mut text = String::new();
        let mut count = 0;
        let mut skipped = 0;
        let mut limited = false;
        'dirs: while let Some(dir) = stack.pop() {
            if stale() {
                return Err("stale");
            }
            let Ok(_held) = lock_chain(&dir) else {
                skipped += 1;
                continue;
            };
            let entries = match fs::read_dir(&dir) {
                Ok(e) => e,
                Err(_) if dir == root => return Err("access"),
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            for e in entries {
                if stale() {
                    return Err("stale");
                }
                let Ok(e) = e else {
                    skipped += 1;
                    continue;
                };
                let Ok(meta) = e.metadata() else {
                    skipped += 1;
                    continue;
                };
                if !acceptable(&meta) {
                    skipped += 1;
                    continue;
                }
                let p = e.path();
                if meta.is_dir() {
                    if folders >= MAX_DIRS || p.components().count() > 64 {
                        limited = true;
                        skipped += 1;
                        continue;
                    }
                    folders += 1;
                    stack.push(p);
                    continue;
                }
                let Some(name) = p.strip_prefix(&root).ok().and_then(Path::to_str) else {
                    skipped += 1;
                    continue;
                };
                if name.contains(['\n', '\r', ':']) || name.chars().any(char::is_control) {
                    skipped += 1;
                    continue;
                }
                if count >= LIMIT || text.len() + name.len() + 1 > MAX_BYTES {
                    limited = true;
                    break 'dirs;
                }
                text.push_str(&name.replace('\\', "/"));
                text.push('\n');
                count += 1;
            }
        }
        if stale() {
            return Err("stale");
        }
        let index = Index::build(&text, true).map_err(|_| "index")?;
        if stale() {
            return Err("stale");
        }
        let stats = Summary {
            files: count,
            skipped,
            limited,
            aliases: index.capped_entries(),
        };
        Ok(Self {
            root,
            index,
            stats,
            ranker: Ranker::new(COMMON).map_err(|_| "index")?,
        })
    }
    pub fn search(
        &self,
        text: String,
        mode: Mode,
        filter: (String, Kind),
        start: usize,
        stale: impl FnMut() -> bool,
    ) -> R<Results> {
        let (extension, kind) = filter;
        let mode = if text.is_empty() { Mode::Literal } else { mode };
        if text.len() > 1024 || extension.len() > 128 {
            return Err("term");
        }
        let q = Query {
            text,
            mode,
            extension,
            kind,
            folder: String::new(),
        };
        let data = self
            .ranker
            .page(&self.index, &q, start, PAGE, stale)
            .map_err(|_| "term")?
            .ok_or("stale")?;
        Ok(Results {
            total: data.total,
            rows: data.paths.into_iter().map(str::to_owned).collect(),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    // Windows TEMP can be below a hidden AppData directory. Use a visible
    // test working directory under the same policy as the file picker.
    fn fixture() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("quickfind-fixture-")
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap()
    }
    #[cfg(windows)]
    #[test]
    fn hidden_ancestor_blocks_selection() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
        let tmp = fixture();
        let parent = tmp.path().join("hidden");
        let child = parent.join("input");
        fs::create_dir_all(&child).unwrap();
        assert!(Catalog::scan(child.clone(), || false).is_ok());
        let path: Vec<u16> = parent.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: this points to a live, nul-terminated path in a new fixture.
        assert_ne!(
            unsafe { SetFileAttributesW(path.as_ptr(), FILE_ATTRIBUTE_HIDDEN) },
            0
        );
        assert!(matches!(Catalog::scan(child, || false), Err("scope")));
    }
    #[test]
    fn live_names_only() {
        let tmp = fixture();
        let d = tmp.path().join("input");
        fs::create_dir(&d).unwrap();
        fs::write(d.join("银行账单.pdf"), "unsearchabletext").unwrap();
        for n in 0..85 {
            fs::write(d.join(format!("file{n}.md")), b"").unwrap();
        }
        let c = Catalog::scan(d.clone(), || false).unwrap();
        assert_eq!(c.stats.files, 86);
        for (mode, text, count) in [
            (Mode::Pinyin, "yinhang", 1),
            (Mode::Initials, "yh", 1),
            (Mode::Literal, "FILE", 85),
            (Mode::Literal, "unsearchabletext", 0),
        ] {
            let x = c
                .search(text.into(), mode, ("".into(), Kind::All), 0, || false)
                .unwrap();
            assert_eq!(x.total, count);
        }
        assert_eq!(
            c.search(
                "file".into(),
                Mode::Literal,
                ("md".into(), Kind::All),
                80,
                || false
            )
            .unwrap()
            .rows
            .len(),
            5
        );
        assert_eq!(
            c.search(
                "file".into(),
                Mode::Literal,
                ("pdf".into(), Kind::All),
                0,
                || false
            )
            .unwrap()
            .total,
            0
        );
        assert!(c
            .search(
                "file".into(),
                Mode::Literal,
                ("".into(), Kind::All),
                0,
                || true
            )
            .is_err());
        assert!(Catalog::scan(d.clone(), || true).is_err());
        assert!(verified(&d, "../file0.md").is_err());
        assert!(verified(&d, "file0.md").is_ok());
        fs::rename(d.join("file0.md"), d.join("new.md")).unwrap();
        assert!(verified(&d, "file0.md").is_err());
    }
    #[cfg(unix)]
    #[test]
    fn outside_is_excluded() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        fs::create_dir(&root).unwrap();
        std::os::unix::fs::symlink(tmp.path(), root.join("loop")).unwrap();
        let c = Catalog::scan(root.clone(), || false).unwrap();
        assert_eq!((c.stats.files, c.stats.skipped), (0, 1));
        assert!(Catalog::scan(root.join("loop"), || false).is_err());
    }
}
