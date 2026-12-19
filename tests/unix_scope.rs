#![cfg(unix)]
// Exercise the actual Unix launcher without building the Tauri desktop.
#[path = "../src/shell.rs"]
mod shell;

use quickfind::library::{
    actions::{Action, Selection},
    storage::Storage,
    validate, Library, Page, Root,
};
use quickfind_search::{Kind, Mode};
use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

// macOS temporary paths may start with the /var symlink. Use the actual
// test directory so the fixture itself meets the no-symlink scope policy.
fn fixture() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

fn scan(dir: &Path) -> Library {
    Library::scan(vec![Root::grant(dir.to_owned()).unwrap()], || false, |_| {}).unwrap()
}
fn search(db: &Library, query: &str) -> Page {
    db.search(
        query.into(),
        Mode::Literal,
        ("".into(), Kind::All),
        0,
        || false,
    )
    .unwrap()
}
fn exact(db: &Library, query: &str, path: &Path) {
    let page = search(db, query);
    assert_eq!(page.rows, [path.to_str().unwrap()]);
    let (mut selected, page) = Selection::capture(db, 1, 2, page, || false).unwrap();
    let id = selected.assign(None, page).ids[0];
    assert_eq!(selected.resolve(db, 1, 2, id, Action::Open).unwrap(), path);
    assert!(selected.resolve(db, 1, 3, id, Action::Open).is_err());
}
fn cache(db: &Library, temp: &Path) -> Library {
    let store = Storage::inside(temp.join("cache"));
    store.publish(store.prepare(db, || false).unwrap()).unwrap();
    store.restore(|| false).unwrap().unwrap()
}
#[test]
fn chinese_directory() {
    let tmp = fixture();
    let root = tmp.path().join("中文资料");
    fs::create_dir(&root).unwrap();
    let leaf = root.join("工作文档.txt");
    fs::write(&leaf, b"").unwrap();
    let db = scan(&root);
    exact(&db, "工作", &leaf);
    exact(&cache(&db, tmp.path()), "path:中文资料 工作", &leaf);
    assert_eq!(
        db.search(
            "gongzuo".into(),
            Mode::Pinyin,
            ("".into(), Kind::All),
            0,
            || false
        )
        .unwrap()
        .total,
        1
    );
}
#[test]
fn literal_backslash_root() {
    let tmp = fixture();
    let root = tmp.path().join(r"中文\资料");
    fs::create_dir(&root).unwrap();
    let file = root.join("工作.md");
    fs::write(&file, b"").unwrap();
    let db = scan(&root);
    exact(&db, "工作", &file);
    exact(&cache(&db, tmp.path()), r"path:中文\资料 工作", &file);
}
#[test]
fn literal_backslash_leaves() {
    let tmp = fixture();
    let root = tmp.path().join("root");
    let sub = root.join(r"客户\会议");
    fs::create_dir_all(&sub).unwrap();
    let file = sub.join(r"计划\工作.md");
    fs::write(&file, b"").unwrap();
    let db = scan(&root);
    exact(&db, "工作", &file);
    exact(&db, r"计划\工作", &file);
    exact(&cache(&db, tmp.path()), r"path:客户\会议 工作", &file);
}
#[test]
fn distinct_case_and_deltas() {
    let tmp = fixture();
    let dir = tmp.path().join("root");
    fs::create_dir(&dir).unwrap();
    for f in ["README", "Readme"] {
        fs::write(dir.join(f), b"").unwrap();
    }
    let db = scan(&dir);
    if fs::read_dir(&dir).unwrap().count() != 2 {
        // Default macOS volumes may preserve case but expose only one entry.
        assert_eq!(search(&cache(&db, tmp.path()), "readme").total, 1);
        return;
    }
    assert_eq!(search(&db, "readme").total, 2);
    let mut db = cache(&db, tmp.path());
    fs::remove_file(dir.join("Readme")).unwrap();
    db.reconcile(0, Path::new("Readme")).unwrap();
    exact(&db, "readme", &dir.join("README"));
    fs::write(dir.join("Readme"), b"").unwrap();
    db.reconcile(0, Path::new("Readme")).unwrap();
    assert_eq!(search(&db, "readme").total, 2);
    assert_eq!(search(&cache(&db, tmp.path()), "readme").total, 2);
}
#[test]
fn legal_punctuation_and_unsupported_controls() {
    let tmp = fixture();
    let folders = tmp.path().join("测试");
    fs::create_dir(&folders).unwrap();
    for f in ["工作:1", "工作.", "工作 ", "工作\nx"] {
        fs::write(folders.join(f), b"").unwrap();
    }
    let db = scan(&folders);
    assert_eq!((db.stats.files, db.stats.skipped), (3, 1));
    assert_eq!(search(&cache(&db, tmp.path()), "工作").total, 3);
}
#[test]
fn refuse_control_root() {
    let tmp = fixture();
    let dir = tmp.path().join("目录\nX");
    fs::create_dir(&dir).unwrap();
    assert!(Root::grant(dir).is_err());
}
#[test]
fn links_not_indexed_or_granted() {
    let tmp = fixture();
    let root = tmp.path().join("selected");
    let out = tmp.path().join("fixture");
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(out.join("folder")).unwrap();
    fs::write(out.join("outside"), b"").unwrap();
    symlink(&out, root.join("link")).unwrap();
    symlink(out.join("outside"), root.join("filelink")).unwrap();
    let db = scan(&root);
    assert_eq!(
        (db.stats.files, db.stats.folders, db.stats.skipped),
        (0, 0, 2)
    );
    assert!(Root::grant(root.join("link")).is_err());
    assert!(Root::grant(root.join("link/folder")).is_err());
}
#[test]
fn symlink_with_trailing_separator() {
    let tmp = fixture();
    let out = tmp.path().join("fixture");
    fs::create_dir(&out).unwrap();
    symlink(&out, tmp.path().join("link")).unwrap();
    for suffix in ["link/", "link/.", "link//"] {
        assert!(Root::grant(tmp.path().join(suffix)).is_err(), "{suffix}");
    }
}
#[test]
fn roots_are_scoped() {
    let tmp = fixture();
    let root = tmp.path().join("selected");
    fs::create_dir_all(root.join("sub")).unwrap();
    let granted = Root::grant(root.clone()).unwrap();
    assert!(validate(&[granted.clone(), Root::grant(root.join("sub")).unwrap()]).is_err());
    assert!(Root::grant(root.join("sub/..")).is_err());
    assert!(Root::grant(PathBuf::from("/")).is_err());
    assert!(Root::grant(PathBuf::from("relative")).is_err());
    fs::rename(&root, tmp.path().join("old")).unwrap();
    fs::create_dir(&root).unwrap();
    assert!(granted.validate().is_err());
}

#[test]
fn literal_paths_do_not_alias_nested_names() {
    let tmp = fixture();
    let root = tmp.path().join("selected");
    fs::create_dir_all(root.join("客户")).unwrap();
    let literal = root.join(r"客户\资料.md");
    let nested = root.join("客户/资料.md");
    fs::write(&literal, b"").unwrap();
    fs::write(&nested, b"").unwrap();
    let mut db = cache(&scan(&root), tmp.path());
    exact(&db, r"客户\资料", &literal);
    exact(&db, "path:客户 资料", &nested);
    fs::remove_file(&literal).unwrap();
    db.reconcile(0, Path::new(r"客户\资料.md")).unwrap();
    exact(&db, "资料", &nested);
}

#[test]
fn replaced_directory_invalidates_action() {
    let tmp = fixture();
    let root = tmp.path().join("selected");
    fs::create_dir_all(root.join("dir")).unwrap();
    let file = root.join("dir/item.txt");
    fs::write(&file, b"").unwrap();
    let db = scan(&root);
    let (mut selected, page) =
        Selection::capture(&db, 1, 2, search(&db, "item"), || false).unwrap();
    let id = selected.assign(None, page).ids[0];
    let out = tmp.path().join("moved");
    fs::rename(root.join("dir"), &out).unwrap();
    symlink(&out, root.join("dir")).unwrap();
    assert!(selected.resolve(&db, 1, 2, id, Action::Open).is_err());
}
