//! Use a moving offset for dense substring matches. For a large jump, search
//! the remaining suffix instead of scanning the gap row by row.
use super::{Index, Mode, Query};
use std::collections::BTreeSet;
pub(super) fn locate<T>(
    rows: &[T],
    cursor: &mut usize,
    pos: u32,
    offset: impl Fn(&T) -> u32,
) -> usize {
    let mut i = *cursor;
    if i + 8 < rows.len() && offset(&rows[i + 8]) <= pos {
        i += 8;
        i += rows[i + 1..].partition_point(|v| offset(v) <= pos);
    } else {
        while i + 1 < rows.len() && offset(&rows[i + 1]) <= pos {
            i += 1;
        }
    }
    *cursor = i;
    i
}
const DENSE: usize = 256;
fn set(bits: &mut [u64], id: u32) {
    bits[id as usize / 64] |= 1u64 << (id % 64);
}
type Candidates<'a> = Option<(usize, Vec<&'a str>)>;
impl Index {
    /// Returns the exact count and an ordered prefix for literal hits. All
    /// phonetic hits remain eligible because the ranker may reorder them.
    pub fn candidates(
        &self,
        q: &Query,
        end: usize,
        stale: impl FnMut() -> bool,
    ) -> Result<Candidates<'_>, String> {
        self.candidates_filtered(q, end, stale, None)
    }
    /// Apply the extra predicate before counting, ordering or limiting a page.
    pub fn candidates_filtered(
        &self,
        q: &Query,
        end: usize,
        mut stale: impl FnMut() -> bool,
        accept: Option<super::HitFilter<'_>>,
    ) -> Result<Candidates<'_>, String> {
        let mut sparse = Vec::new();
        let mut changes = BTreeSet::new();
        let mut bits = Vec::new();
        let mut count = 0usize;
        let emit = |id, path| {
            let Some(id) = id else {
                changes.insert(path);
                return;
            };
            count += 1;
            if count <= DENSE {
                sparse.push(id);
                return;
            }
            if bits.is_empty() {
                bits.resize(self.display_order.len().div_ceil(64), 0u64);
                for n in sparse.drain(..) {
                    set(&mut bits, n);
                }
            }
            set(&mut bits, id);
        };
        // Keep the original monomorphized fast path for ordinary queries.
        let complete = match accept {
            Some(test) => {
                self.scan::<true, true>(q, test.require_alias, test.accept, &mut stale, emit)?
            }
            None => self.scan::<true, false>(q, false, |_, _, _| true, &mut stale, emit)?,
        };
        if !complete || stale() {
            return Ok(None);
        }
        count += changes.len();
        let take = if q.text.is_empty() || q.mode == Mode::Literal {
            count.min(end)
        } else {
            count
        };
        let mut out = Vec::with_capacity(take);
        let mut extra = changes.into_iter().peekable();
        let dense = !bits.is_empty();
        if !dense {
            sparse.sort_unstable_by_key(|&id| self.original(id));
        }
        let order = if dense { &self.display_order } else { &sparse };
        for (n, &id) in order.iter().enumerate() {
            if n % 512 == 0 && stale() {
                return Ok(None);
            }
            if out.len() == take {
                break;
            }
            if dense && bits[id as usize / 64] & (1u64 << (id % 64)) == 0 {
                continue;
            }
            let value = self.original(id);
            while out.len() < take && extra.peek().is_some_and(|&next| next < value) {
                out.push(extra.next().unwrap());
            }
            if out.len() < take {
                out.push(value);
            }
        }
        for (n, v) in extra.take(take - out.len()).enumerate() {
            if n % 256 == 0 && stale() {
                return Ok(None);
            }
            out.push(v);
        }
        debug_assert_eq!(out.len(), take);
        Ok(Some((count, out)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_dense_updates_and_case() {
        for n in [0, 1, 255, 256, 257, 258, 4096] {
            let src = (0..n)
                .rev()
                .map(|i| format!("{}/x银行{i}.md", if i % 2 == 0 { "aa" } else { "Z" }))
                .collect::<Vec<_>>()
                .join("\n");
            let mut idx = Index::build(&src, true).unwrap();
            if n > 0 {
                idx.change(Some("aa/x银行0.md"), Some("A/x银行别名.md"))
                    .unwrap();
            }
            for x in [
                "A/xxx银行0.md",
                "ZZ/xxx银行.md",
                "zz/xxx银行9.md",
                "b/xxx银行B.md",
            ] {
                idx.change(None, Some(x)).unwrap();
            }
            for (mode, text) in [
                (Mode::Literal, "x"),
                (Mode::Initials, "h"),
                (Mode::Pinyin, "yinxing"),
                (Mode::Literal, "x0"),
                (Mode::Literal, "银"),
            ] {
                for folder in ["", "aa", "z"] {
                    let q = Query {
                        mode,
                        text: text.into(),
                        extension: "md".into(),
                        kind: Default::default(),
                        folder: folder.into(),
                    };
                    let full = idx.search(&q).unwrap();
                    for end in [0, 1, 5, 20, 256, usize::MAX] {
                        let (count, items) = idx.candidates(&q, end, || false).unwrap().unwrap();
                        assert_eq!(count, full.len());
                        let stop = if mode == Mode::Literal {
                            end.min(count)
                        } else {
                            count
                        };
                        assert_eq!(items, full[..stop]);
                    }
                }
            }
        }
    }
}
