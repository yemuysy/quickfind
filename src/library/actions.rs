//! The webview can only request an action on a row from its latest response.
use super::{chain, identity, Library, Page, R};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Open,
    Reveal,
    Properties,
    CopyPath,
    CopyName,
    Parent,
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    display: String,
    folder: bool,
    object: Option<[u64; 2]>,
    parent: Option<[u64; 2]>,
}
#[derive(Debug)]
pub struct Selection {
    generation: u64,
    request: u64,
    rows: Vec<(u64, Row)>,
}
#[derive(Serialize)]
pub struct Results {
    #[serde(flatten)]
    pub page: Page,
    pub ids: Vec<u64>,
}
impl Selection {
    pub fn capture(
        db: &Library,
        generation: u64,
        request: u64,
        page: Page,
        stale: impl Fn() -> bool,
    ) -> R<(Self, Page)> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut rows = Vec::with_capacity(page.rows.len());
        for (display, &folder) in page.rows.iter().zip(&page.folders) {
            if stale() {
                return Err("stale");
            }
            let path = Path::new(display);
            let parent = path.parent().and_then(|p| {
                let _guards = chain(p).ok()?;
                identity(p).ok()
            });
            let object =
                parent.and_then(|_| db.verify(display, folder).and_then(|p| identity(&p)).ok());
            rows.push((
                NEXT.fetch_add(1, Ordering::Relaxed),
                Row {
                    display: display.clone(),
                    folder,
                    object,
                    parent,
                },
            ));
        }
        Ok((
            Self {
                generation,
                request,
                rows,
            },
            page,
        ))
    }
    pub fn assign(&mut self, previous: Option<&Self>, page: Page) -> Results {
        if let Some(prev) = previous.filter(|p| p.generation == self.generation) {
            for (id, row) in &mut self.rows {
                if row.object.is_some() {
                    if let Some((prior, _)) = prev.rows.iter().find(|(_, old)| old == row) {
                        *id = *prior;
                    }
                }
            }
        }
        Results {
            page,
            ids: self.rows.iter().map(|(id, _)| *id).collect(),
        }
    }
    pub fn resolve(
        &self,
        db: &Library,
        generation: u64,
        request: u64,
        id: u64,
        action: Action,
    ) -> R<PathBuf> {
        if (generation, request) != (self.generation, self.request) {
            return Err("gone");
        }
        let (_, row) = self.rows.iter().find(|(key, _)| *key == id).ok_or("gone")?;
        let parent = Path::new(&row.display).parent().ok_or("gone")?;
        let root = db
            .roots
            .iter()
            .find(|r| parent.starts_with(&r.path))
            .ok_or("scope")?;
        root.validate()?;
        let _guards = chain(parent)?;
        if Some(identity(parent)?) != row.parent {
            return Err("gone");
        }
        if action == Action::Parent {
            return Ok(parent.components().collect());
        }
        let p = db.verify(&row.display, row.folder)?;
        if Some(identity(&p)?) != row.object {
            return Err("gone");
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Root;
    fn fixture() -> (tempfile::TempDir, Library, PathBuf) {
        let tmp = tempfile::Builder::new()
            .prefix("qa-results-")
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let path = tmp.path().join("项目 & 工作 (A)").join("预算 #1.txt");
        std::fs::create_dir(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "data").unwrap();
        let db = Library::scan(
            vec![Root::grant(tmp.path().into()).unwrap()],
            || false,
            |_| {},
        )
        .unwrap();
        (tmp, db, path)
    }
    fn capture(db: &Library, p: &Path) -> (Selection, u64) {
        let page = Page {
            rows: vec![p.to_str().unwrap().replace('\\', "/")],
            folders: vec![p.is_dir()],
            total: 1,
        };
        let (mut sel, page) = Selection::capture(db, 1, 2, page, || false).unwrap();
        let id = sel.assign(None, page).ids[0];
        (sel, id)
    }
    #[test]
    fn binds_to_scope_request_and_object() {
        let (_tmp, db, p) = fixture();
        let (sel, id) = capture(&db, &p);
        for (g, n, i) in [(0, 2, id), (1, 3, id), (1, 2, id + 1)] {
            assert!(sel.resolve(&db, g, n, i, Action::Open).is_err());
        }
        for a in [
            Action::Open,
            Action::Reveal,
            Action::Properties,
            Action::CopyName,
            Action::CopyPath,
        ] {
            assert_eq!(sel.resolve(&db, 1, 2, id, a).unwrap(), p);
        }
        let parent = p.parent().unwrap();
        let (dir, k) = capture(&db, parent);
        assert_eq!(dir.resolve(&db, 1, 2, k, Action::Open).unwrap(), parent);
        std::fs::rename(&p, p.with_extension("old")).unwrap();
        assert_eq!(sel.resolve(&db, 1, 2, id, Action::Parent).unwrap(), parent);
        std::fs::write(&p, "replacement").unwrap();
        assert!(sel.resolve(&db, 1, 2, id, Action::Open).is_err());
        std::fs::rename(parent, parent.with_extension("old")).unwrap();
        std::fs::create_dir(parent).unwrap();
        assert!(sel.resolve(&db, 1, 2, id, Action::Parent).is_err());
        assert!(dir.resolve(&db, 1, 2, k, Action::Open).is_err());
    }
    #[test]
    fn stable_selection_across_refresh_but_never_across_replacement() {
        let (_tmp, db, p) = fixture();
        let (sel, id) = capture(&db, &p);
        let next = || {
            let page = Page {
                rows: vec![p.to_str().unwrap().replace('\\', "/")],
                folders: vec![false],
                total: 1,
            };
            let (mut s, r) = Selection::capture(&db, 1, 3, page, || false).unwrap();
            s.assign(Some(&sel), r).ids[0]
        };
        assert_eq!(next(), id);
        std::fs::rename(&p, p.with_extension("old")).unwrap();
        std::fs::write(&p, "new").unwrap();
        assert_ne!(next(), id);
    }
}
