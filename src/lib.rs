//! Local directory checks shared by the initial scan and live updates.
pub mod library;
#[cfg(windows)]
use std::path::Component;
use std::{fs, path::Path};
pub type R<T> = Result<T, &'static str>;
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
#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{storage::Storage, Library, Root};
    use quickfind_search::{Kind, Mode};
    use std::path::PathBuf;
    fn scan(path: PathBuf, stop: impl Fn() -> bool) -> R<Library> {
        Library::scan(vec![Root::grant(path)?], stop, |_| {})
    }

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
        assert!(scan(child.clone(), || false).is_ok());
        let path: Vec<u16> = parent.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: this points to a live, nul-terminated path in a new fixture.
        assert_ne!(
            unsafe { SetFileAttributesW(path.as_ptr(), FILE_ATTRIBUTE_HIDDEN) },
            0
        );
        assert!(matches!(scan(child, || false), Err("scope")));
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
        let c = scan(d.clone(), || false).unwrap();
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
        assert!(scan(d.clone(), || true).is_err());
        assert!(c
            .verify(d.join("../file0.md").to_str().unwrap(), false)
            .is_err());
        assert!(c
            .verify(d.join("file0.md").to_str().unwrap(), false)
            .is_ok());
        fs::rename(d.join("file0.md"), d.join("new.md")).unwrap();
        assert!(c
            .verify(d.join("file0.md").to_str().unwrap(), false)
            .is_err());
    }
    #[cfg(unix)]
    #[test]
    fn outside_is_excluded() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        fs::create_dir(&root).unwrap();
        std::os::unix::fs::symlink(tmp.path(), root.join("loop")).unwrap();
        let c = scan(root.clone(), || false).unwrap();
        assert_eq!((c.stats.files, c.stats.skipped), (0, 1));
        assert!(scan(root.join("loop"), || false).is_err());
    }
    fn query(lib: &Library, text: &str, kind: Kind, offset: usize) -> library::Page {
        lib.search(
            text.to_owned(),
            Mode::Literal,
            ("".to_owned(), kind),
            offset,
            || false,
        )
        .unwrap()
    }
    #[test]
    fn volumes_and_pagination() {
        let tmp = fixture();
        let left = tmp.path().join("left");
        let right = tmp.path().join("right");
        fs::create_dir_all(left.join("工作")).unwrap();
        fs::create_dir_all(right.join("工作")).unwrap();
        for i in 0..39 {
            fs::write(left.join(format!("工作{i}.txt")), b"").unwrap();
        }
        fs::write(right.join("工作").join("计划.md"), b"").unwrap();
        let roots = vec![
            Root::grant(left.clone()).unwrap(),
            Root::grant(right.clone()).unwrap(),
        ];
        assert!(library::validate(&[roots[0].clone(), roots[0].clone()]).is_err());
        assert!(
            library::validate(&[roots[0].clone(), Root::grant(left.join("工作")).unwrap()])
                .is_err()
        );
        let db = Library::scan(roots, || false, |_| {}).unwrap();
        let a = query(&db, "工作", Kind::All, 0);
        let b = query(&db, "工作", Kind::All, 40);
        assert_eq!(
            (a.total, a.rows.len(), b.total, b.rows.len()),
            (41, 40, 41, 1)
        );
        assert_eq!(a.folders.iter().filter(|b| **b).count(), 1);
        assert_ne!(a.rows.last(), b.rows.first());
        let folders = query(&db, "", Kind::Folder, 0);
        assert_eq!(folders.total, 2);
        for row in folders.rows {
            assert!(db.verify(&row, true).is_ok());
            assert!(db.verify(&row, false).is_err());
        }
        assert_eq!(query(&db, "", Kind::Document, 0).total, 40);
        assert_eq!(
            db.search(
                "".into(),
                Mode::Literal,
                ("txt".into(), Kind::Folder),
                0,
                || false
            )
            .unwrap()
            .total,
            0
        );
    }
    #[test]
    fn restore_rechecks_root_and_checksum() {
        let tmp = fixture();
        let input = tmp.path().join("scope");
        fs::create_dir_all(input.join("one")).unwrap();
        fs::write(input.join("one/test.txt"), b"").unwrap();
        let cache = Storage::inside(tmp.path().join("cache"));
        assert!(cache.restore(|| false).unwrap().is_none());
        let db = scan(input.clone(), || false).unwrap();
        assert!(matches!(cache.prepare(&db, || true), Err("stale")));
        cache
            .publish(cache.prepare(&db, || false).unwrap())
            .unwrap();
        let c = cache.restore(|| false).unwrap().unwrap();
        assert_eq!(query(&c, "test", Kind::All, 0).total, 1);
        assert_eq!(query(&c, "one", Kind::Folder, 0).total, 1);
        assert!(matches!(cache.restore(|| true), Err("stale")));
        fs::rename(&input, tmp.path().join("old")).unwrap();
        fs::create_dir(&input).unwrap();
        assert!(cache.restore(|| false).is_err());
        assert!(c
            .verify(&query(&c, "test", Kind::All, 0).rows[0], false)
            .is_err());
        fs::write(tmp.path().join("cache/index-v1.qfi"), [0; 64]).unwrap();
        assert!(matches!(cache.restore(|| false), Err("storage")));
        cache.clear().unwrap();
        cache.clear().unwrap();
        assert!(cache.restore(|| false).unwrap().is_none());
    }
    #[test]
    fn subtree_insert_move_delete() {
        let tmp = fixture();
        let mut c = scan(tmp.path().into(), || false).unwrap();
        assert!(c.reconcile(0, Path::new("../untrusted")).is_err());
        assert!(c.reconcile(2, Path::new("filename")).is_err());
        let old = tmp.path().join("old");
        fs::create_dir_all(old.join("sub")).unwrap();
        fs::write(old.join("sub/test.md"), b"").unwrap();
        c.reconcile(0, Path::new("old")).unwrap();
        assert_eq!((c.stats.files, c.stats.folders), (1, 2));
        fs::rename(&old, tmp.path().join("new")).unwrap();
        c.reconcile(0, Path::new("old")).unwrap();
        c.reconcile(0, Path::new("new")).unwrap();
        let p = query(&c, "test", Kind::Document, 0);
        assert_eq!(p.total, 1);
        assert!(p.rows[0].ends_with("/new/sub/test.md"));
        fs::remove_file(tmp.path().join("new/sub/test.md")).unwrap();
        c.reconcile(0, Path::new("new/sub/test.md")).unwrap();
        assert_eq!(query(&c, "test", Kind::All, 0).total, 0);
        fs::remove_dir(tmp.path().join("new/sub")).unwrap();
        fs::remove_dir(tmp.path().join("new")).unwrap();
        c.reconcile(0, Path::new("new")).unwrap();
        assert_eq!((c.stats.files, c.stats.folders), (0, 0));
    }
}
