//! Stable window of the primary readings followed by every fallback match.
//! Counts apply to the original candidate set and to the returned page separately.
use super::{Index, Mode, Query, Ranker, norm};

#[derive(Debug)]
pub struct Page<'a> {
    pub paths: Vec<&'a str>,
    pub preferred_on_page: usize,
    pub total: usize,
}

impl Ranker {
    /// A cancelled request has no publishable result. The caller must also
    /// check the query generation at publication, after this function returns.
    pub fn page<'a>(
        &self,
        index: &'a Index,
        q: &Query,
        start: usize,
        size: usize,
        stale: impl FnMut() -> bool,
    ) -> Result<Option<Page<'a>>, String> {
        self.page_filtered(index, q, start, size, stale, None)
    }
    pub fn page_filtered<'a>(
        &self,
        index: &'a Index,
        q: &Query,
        start: usize,
        size: usize,
        mut stale: impl FnMut() -> bool,
        accept: Option<quickfind_search::HitFilter<'_>>,
    ) -> Result<Option<Page<'a>>, String> {
        if !(1..=256).contains(&size) {
            return Err("每页应为 1 到 256 项 / Page size must be 1 to 256".into());
        }
        if stale() {
            return Ok(None);
        }
        let Some((total, mut candidates)) =
            index.candidates_filtered(q, start.saturating_add(size), &mut stale, accept)?
        else {
            return Ok(None);
        };
        if stale() {
            return Ok(None);
        }
        let start = start.min(total);
        let end = start.saturating_add(size).min(total);
        let mut paths = Vec::with_capacity(end - start);
        if q.text.is_empty() || q.mode == Mode::Literal || start == end {
            paths.extend_from_slice(&candidates[start..end]);
            return Ok(Some(Page {
                preferred_on_page: paths.len(),
                paths,
                total,
            }));
        }
        let needle = norm(&q.text);
        let mut scratch = String::new();
        let mut primary = 0;
        let mut fallback = 0;
        for i in 0..total {
            if i % 64 == 0 && stale() {
                return Ok(None);
            }
            let path = candidates[i];
            self.primary(path, q.mode == Mode::Initials, &mut scratch);
            if scratch.contains(&needle) {
                if primary >= start {
                    paths.push(path);
                }
                primary += 1;
                if primary == end {
                    break;
                }
            } else {
                // Keep the fallback prefix in consumed slots. No second large
                // allocation. If preferred hits fill the window, stop early.
                if fallback < end {
                    candidates[fallback] = path;
                    fallback += 1;
                }
            }
        }
        let preferred_on_page = paths.len();
        if primary < end {
            debug_assert!(end - primary <= fallback);
            paths.extend_from_slice(&candidates[start.saturating_sub(primary)..end - primary]);
        }
        if stale() {
            return Ok(None);
        }
        Ok(Some(Page {
            paths,
            preferred_on_page,
            total,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::COMMON;
    fn check(idx: &Index, r: &Ranker) {
        for (mode, text) in [
            (Mode::Pinyin, "yinxing"),
            (Mode::Initials, "yx"),
            (Mode::Initials, "yh"),
            (Mode::Literal, "银"),
            (Mode::Pinyin, "notfound"),
            (Mode::Initials, "z"),
            (Mode::Pinyin, "chang"),
            (Mode::Pinyin, "lü"),
        ] {
            for (folder, ext) in [("", ""), ("b", "txt"), ("", "md")] {
                let q = Query {
                    mode,
                    text: text.into(),
                    kind: Default::default(),
                    folder: folder.into(),
                    extension: ext.into(),
                };
                let all = r.search(idx, &q).unwrap();
                for size in [1, 2, 3, 5, 20, 256] {
                    for offset in (0..all.paths.len() + 2).chain([usize::MAX]) {
                        let p = r.page(idx, &q, offset, size, || false).unwrap().unwrap();
                        let lo = offset.min(all.paths.len());
                        let hi = (lo + size).min(all.paths.len());
                        assert_eq!(p.total, all.paths.len());
                        assert_eq!(
                            p.preferred_on_page,
                            all.preferred.min(hi).saturating_sub(lo)
                        );
                        assert_eq!(p.paths, all.paths[lo..hi]);
                    }
                }
            }
        }
    }
    #[test]
    fn equivalence_before_and_after_rename() {
        let src = "a/银行.md\nb/银杏.txt\nc/银行.txt\nb/银行.txt\nb/银杏.md\nb/银行业.md\nb/旅行.txt\na/朝代.md\nb/朝霞.md\nc/长度.txt";
        let mut idx = Index::build(src, true).unwrap();
        let r = Ranker::new(COMMON).unwrap();
        check(&idx, &r);
        idx.change(Some("b/银杏.txt"), Some("b/银杏2.txt")).unwrap();
        idx.change(Some("b/银行.txt"), None).unwrap();
        idx.change(None, Some("a/银杏0.md")).unwrap();
        check(&idx, &r);
    }
    #[test]
    fn cancellation_and_bounds() {
        let src = (0..4096)
            .map(|i| format!("t/{i}银行.md"))
            .collect::<Vec<_>>()
            .join("\n");
        let idx = Index::build(&src, true).unwrap();
        let q = Query {
            mode: Mode::Initials,
            text: "yx".into(),
            kind: Default::default(),
            folder: String::new(),
            extension: String::new(),
        };
        let r = Ranker::new(COMMON).unwrap();
        for limit in [1, 2, 3, 9, 66, 67] {
            let mut calls = 0;
            assert!(
                r.page(&idx, &q, 0, 5, || {
                    calls += 1;
                    calls >= limit
                })
                .unwrap()
                .is_none()
            );
        }
        for size in [0, 257, usize::MAX] {
            assert!(r.page(&idx, &q, 0, size, || false).is_err());
        }
        let p = r.page(&idx, &q, 4092, 5, || false).unwrap().unwrap();
        assert_eq!((p.paths.len(), p.preferred_on_page, p.total), (4, 0, 4096));
    }
}
