//! Compact immutable base plus an update map. Identity and search case may differ.
use crate::han::Han;
use memchr::memmem;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Copy, Clone, Deserialize, Eq, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Literal,
    Pinyin,
    Initials,
}

#[derive(Deserialize)]
pub struct Query {
    pub mode: Mode,
    pub text: String,
    #[serde(default)]
    pub kind: Kind,
    pub folder: String,
    pub extension: String,
}

#[derive(Copy, Clone, Deserialize, Eq, PartialEq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    All,
    Folder,
    Document,
    Picture,
    Video,
    Audio,
    Archive,
    Code,
    App,
    Other,
}
impl Kind {
    pub fn matches(self, leaf: &str) -> bool {
        use Kind::*;
        if matches!(self, All | Folder) {
            return true;
        }
        let ext = leaf.rsplit_once('.').map_or("", |(_, e)| e);
        self == match ext {
            "pdf" | "txt" | "md" | "rtf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx"
            | "odt" | "ods" | "csv" | "epub" | "wps" | "et" | "dps" => Document,
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "avif" | "svg" | "ico" | "heic"
            | "tif" | "tiff" | "raw" => Picture,
            "mp4" | "m4v" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "flv" | "m2ts" => Video,
            "mp3" | "flac" | "wav" | "m4a" | "opus" | "ape" | "wma" | "ogg" | "aac" => Audio,
            "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" | "zst" | "tgz" | "cab" => Archive,
            "rs" | "go" | "js" | "jsx" | "ts" | "tsx" | "py" | "c" | "h" | "hpp" | "cpp"
            | "java" | "cs" | "swift" | "sh" | "ps1" | "toml" | "html" | "css" | "json" | "sql"
            | "yml" | "yaml" | "vue" | "kt" | "xml" => Code,
            "exe" | "lnk" | "msi" | "msix" | "appx" | "com" | "url" | "bat" | "cmd" => App,
            _ => Other,
        }
    }
}

fn fold(s: &str) -> String {
    if s.is_ascii() {
        s.to_ascii_lowercase()
    } else {
        s.to_lowercase()
    }
}

fn validate(path: &str, unix_names: bool) -> Result<(), String> {
    if (unix_names && path.chars().any(char::is_control))
        || (!unix_names && path.contains(['\r', '\n', '\\', '\0', ':']))
        || path.split('/').any(|c| matches!(c, "" | "." | ".."))
    {
        return Err("需要安全相对路径 / Invalid relative path".into());
    }
    Ok(())
}
fn leaf_offset(p: &str) -> usize {
    p.rfind('/').map_or(0, |pos| pos + 1)
}
fn stem(leaf: &str) -> &str {
    leaf.rsplit_once('.').map_or(leaf, |(s, _)| s)
}

#[derive(Clone, Copy)]
struct Row {
    original: u32,
    folded: u32,
    leaf: u32,
}
struct Extra {
    original: String,
    #[cfg(unix)]
    folded: String,
    full: String,
    initials: String,
}
struct Phonetic {
    han: Han,
    full: String,
    initials: String,
    offsets: Vec<(u32, u32, u32)>,
}
impl Phonetic {
    fn aliases(&self, i: usize, full: bool) -> &str {
        let stream = if full { &self.full } else { &self.initials };
        let start = |x: &(u32, u32, u32)| if full { x.0 as usize } else { x.1 as usize };
        let end = self.offsets.get(i + 1).map_or(stream.len(), start);
        &stream[start(&self.offsets[i])..end]
    }
}
#[path = "dense.rs"]
mod dense;
/// Optional query-local predicate on folded key, basename and active spelling aliases.
type Predicate<'a> = dyn FnMut(&str, &str, &str) -> bool + 'a;
pub struct HitFilter<'a> {
    pub accept: &'a mut Predicate<'a>,
    /// For composite phonetic searches a filename without any spelling
    /// cannot be a hit. A negative-only query must still visit every row.
    pub require_alias: bool,
}

pub struct Index {
    // Unix keys retain the exact spelling. Windows keys are case insensitive.
    unix_names: bool,
    // Allocate a second order only when key and display collations differ.
    display_order: Option<Vec<u32>>,
    original: String,
    folded: String,
    rows: Vec<Row>,
    order: Vec<u32>,
    delta: BTreeMap<String, Option<Extra>>,
    phones: Option<Phonetic>,
}

impl Index {
    /// Number of clipped stem expansions since this index was built.
    pub fn capped_entries(&self) -> usize {
        self.phones.as_ref().map_or(0, |ph| ph.han.capped)
    }

    pub fn build(data: &str, pinyin: bool) -> Result<Self, String> {
        Self::build_with_keys(data, pinyin, false)
    }
    pub fn build_native(data: &str, pinyin: bool) -> Result<Self, String> {
        Self::build_with_keys(data, pinyin, cfg!(unix))
    }
    fn build_with_keys(data: &str, pinyin: bool, unix_names: bool) -> Result<Self, String> {
        let n = data.lines().count();
        if data.len() >= (u32::MAX as usize) / 8 {
            return Err("超出实验索引容量 / Experimental index capacity exceeded".into());
        }
        let mut base = Self {
            unix_names,
            display_order: None,
            original: String::with_capacity(data.len()),
            folded: String::with_capacity(data.len()),
            rows: Vec::with_capacity(n + 1),
            order: (0..n as u32).collect(),
            delta: BTreeMap::new(),
            phones: if pinyin {
                Some(Phonetic {
                    han: Han::default(),
                    full: String::new(),
                    initials: String::new(),
                    offsets: Vec::new(),
                })
            } else {
                None
            },
        };
        for (id, p) in data.lines().enumerate() {
            validate(p, unix_names)?;
            let folded = fold(p);
            let leaf = leaf_offset(&folded);
            base.rows.push(Row {
                original: base.original.len() as u32,
                folded: base.folded.len() as u32,
                leaf: (base.folded.len() + leaf) as u32,
            });
            base.original.push_str(p);
            base.original.push('\n');
            base.folded.push_str(&folded);
            base.folded.push('\n');
            if let Some(ph) = &mut base.phones {
                let offset = (ph.full.len() as u32, ph.initials.len() as u32, id as u32);
                if ph
                    .han
                    .append(stem(&folded[leaf..]), &mut ph.full, &mut ph.initials)?
                {
                    ph.full.push('\n');
                    ph.initials.push('\n');
                    ph.offsets.push(offset);
                    if ph.full.len() > u32::MAX as usize || ph.initials.len() > u32::MAX as usize {
                        return Err("超出拼音索引容量 / Phonetic index capacity exceeded".into());
                    }
                }
            }
        }
        base.rows.push(Row {
            original: base.original.len() as u32,
            folded: base.folded.len() as u32,
            leaf: base.folded.len() as u32,
        });
        let mut order = std::mem::take(&mut base.order);
        order.sort_unstable_by(|a, b| base.identity(*a).cmp(base.identity(*b)));
        if order
            .windows(2)
            .any(|w| base.identity(w[0]) == base.identity(w[1]))
        {
            return Err("路径重复 / Duplicate path".into());
        }
        // Native Unix keys already sort by original spelling. Folded keys
        // can often share that order too, even when input rows are shuffled.
        if !unix_names && !order.is_sorted_by_key(|&id| base.original(id)) {
            let mut display: Vec<_> = (0..n as u32).collect();
            display.sort_unstable_by_key(|&id| base.original(id));
            base.display_order = Some(display);
        }
        base.order = order;
        Ok(base)
    }

    fn display_order(&self) -> &[u32] {
        self.display_order.as_deref().unwrap_or(&self.order)
    }

    fn path(&self, id: u32) -> &str {
        let i = id as usize;
        &self.folded[self.rows[i].folded as usize..self.rows[i + 1].folded as usize - 1]
    }
    fn original(&self, id: u32) -> &str {
        let i = id as usize;
        &self.original[self.rows[i].original as usize..self.rows[i + 1].original as usize - 1]
    }
    fn identity(&self, id: u32) -> &str {
        if self.unix_names {
            self.original(id)
        } else {
            self.path(id)
        }
    }
    fn key(&self, path: &str) -> Result<String, String> {
        validate(path, self.unix_names)?;
        Ok(if self.unix_names {
            path.to_owned()
        } else {
            fold(path)
        })
    }
    fn in_base(&self, k: &str) -> bool {
        self.order
            .binary_search_by(|id| self.identity(*id).cmp(k))
            .is_ok()
    }
    fn exists(&self, k: &str) -> bool {
        self.delta
            .get(k)
            .map_or_else(|| self.in_base(k), Option::is_some)
    }
    /// Cursor over current rows, without allocating a full sorted copy.
    pub fn current_rows(&self) -> impl Iterator<Item = &str> {
        self.order
            .iter()
            .copied()
            .filter(|id| !self.delta.contains_key(self.identity(*id)))
            .map(|id| self.original(id))
            .chain(self.delta.values().flatten().map(|e| e.original.as_str()))
    }
    pub fn children(&self, directory: &str) -> Vec<String> {
        let prefix = (if self.unix_names {
            directory.to_owned()
        } else {
            fold(directory)
        }) + "/";
        let first = self
            .order
            .partition_point(|id| self.identity(*id) < prefix.as_str());
        self.order[first..]
            .iter()
            .copied()
            .take_while(|id| self.identity(*id).starts_with(&prefix))
            .filter(|id| !self.delta.contains_key(self.identity(*id)))
            .map(|id| self.original(id).to_owned())
            .chain(
                self.delta
                    .range(prefix.clone()..)
                    .take_while(|(k, _)| k.starts_with(&prefix))
                    .filter_map(|(_, v)| v.as_ref().map(|e| e.original.clone())),
            )
            .collect()
    }
    pub fn original_for(&self, path: &str) -> Option<&str> {
        let k = self.key(path).ok()?;
        if let Some(extra) = self.delta.get(&k) {
            return extra.as_ref().map(|v| v.original.as_str());
        }
        let n = self
            .order
            .binary_search_by(|id| self.identity(*id).cmp(&k))
            .ok()?;
        Some(self.original(self.order[n]))
    }
    pub fn contains_path(&self, path: &str) -> bool {
        self.key(path).is_ok_and(|k| self.exists(&k))
    }
    pub fn change(&mut self, before: Option<&str>, after: Option<&str>) -> Result<(), String> {
        let old = before.map(|p| self.key(p)).transpose()?;
        let new = after.map(|p| self.key(p)).transpose()?;
        if old.is_none() && new.is_none()
            || old.as_ref().is_some_and(|k| !self.exists(k))
            || new != old && new.as_ref().is_some_and(|k| self.exists(k))
        {
            return Err("变更冲突 / Update conflict".into());
        }
        let mut extra = Extra {
            #[cfg(unix)]
            folded: String::new(),
            original: String::new(),
            full: String::new(),
            initials: String::new(),
        };
        if let (Some(k), Some(p)) = (&new, after) {
            extra.original = p.into();
            #[cfg(unix)]
            let k = if self.unix_names {
                extra.folded = fold(k);
                &extra.folded
            } else {
                k
            };
            if let Some(ph) = &mut self.phones {
                ph.han.append(
                    stem(&k[leaf_offset(k)..]),
                    &mut extra.full,
                    &mut extra.initials,
                )?;
            }
        }
        if let Some(k) = old {
            if self.in_base(&k) {
                self.delta.insert(k, None);
            } else {
                self.delta.remove(&k);
            }
        }
        if let Some(k) = new {
            self.delta.insert(k, Some(extra));
        }
        Ok(())
    }

    pub fn search(&self, q: &Query) -> Result<Vec<&str>, String> {
        let mut result = Vec::new();
        self.scan::<false, false>(
            q,
            false,
            |_, _, _| true,
            || false,
            |_, path| result.push(path),
        )?;
        result.sort_unstable();
        Ok(result)
    }

    fn scan<'a, const FAST: bool, const FILTERED: bool>(
        &'a self,
        q: &Query,
        require_alias: bool,
        mut accept: impl FnMut(&str, &str, &str) -> bool,
        mut stale: impl FnMut() -> bool,
        mut emit: impl FnMut(Option<u32>, &'a str),
    ) -> Result<bool, String> {
        let text = fold(&q.text);
        let text = if q.mode == Mode::Literal {
            text
        } else {
            crate::han::normalize(&text)
        };
        if (!FILTERED && text.is_empty() && q.kind == Kind::All && q.extension.is_empty())
            || text.contains(['\r', '\n', '/'])
            || (!self.unix_names && text.contains('\\'))
        {
            return Err("需要文件名查询 / Expected a filename fragment".into());
        }
        let folder = if q.folder.is_empty() {
            String::new()
        } else {
            validate(&q.folder, self.unix_names)?;
            fold(&q.folder) + "/"
        };
        let ext = fold(&q.extension);
        let filters = |p: &str, leaf: &str| {
            p.starts_with(&folder)
                && q.kind.matches(leaf)
                && (ext.is_empty() || leaf.rsplit_once('.').is_some_and(|(_, e)| e == ext))
        };
        let finder = memmem::Finder::new(text.as_bytes());
        let mut cursor = 0;
        let mut last = None;
        let mut hit = |id: u32, aliases: &str| {
            if last == Some(id) {
                return;
            }
            last = Some(id);
            let row = self.rows[id as usize];
            let p = self.path(id);
            let leaf = &p[(row.leaf - row.folded) as usize..];
            if filters(p, leaf)
                && !self.delta.contains_key(self.identity(id))
                && accept(p, leaf, aliases)
            {
                emit(Some(id), self.original(id));
            }
        };
        if text.is_empty() {
            let mut alias_idx = 0;
            let phonetic = if FILTERED && q.mode != Mode::Literal {
                Some(
                    self.phones
                        .as_ref()
                        .ok_or("未开启拼音 / Phonetic index disabled")?,
                )
            } else {
                None
            };
            if let Some(ph) = phonetic.filter(|_| require_alias) {
                for (i, &(_, _, id)) in ph.offsets.iter().enumerate() {
                    if i % 256 == 0 && stale() {
                        return Ok(false);
                    }
                    hit(id, ph.aliases(i, q.mode == Mode::Pinyin));
                }
            } else {
                for n in 0..self.order.len() {
                    if n % 256 == 0 && stale() {
                        return Ok(false);
                    }
                    let mut aliases = "";
                    if let Some(ph) = phonetic
                        && ph.offsets.get(alias_idx).is_some_and(|x| x.2 == n as u32)
                    {
                        aliases = ph.aliases(alias_idx, q.mode == Mode::Pinyin);
                        alias_idx += 1;
                    }
                    hit(n as u32, aliases);
                }
            }
        } else if q.mode == Mode::Literal {
            for (n, pos) in finder.find_iter(self.folded.as_bytes()).enumerate() {
                if FAST && n % 256 == 0 && stale() {
                    return Ok(false);
                }
                let id = if FAST {
                    dense::locate(&self.rows, &mut cursor, pos as u32, |r| r.folded)
                } else {
                    self.rows.partition_point(|r| r.folded <= pos as u32) - 1
                };
                if pos >= self.rows[id].leaf as usize {
                    hit(id as u32, "");
                }
            }
        } else {
            let ph = self
                .phones
                .as_ref()
                .ok_or("未开启拼音 / Phonetic index disabled")?;
            let full = q.mode == Mode::Pinyin;
            let stream = if full { &ph.full } else { &ph.initials };
            for (n, pos) in finder.find_iter(stream.as_bytes()).enumerate() {
                if FAST && n % 256 == 0 && stale() {
                    return Ok(false);
                }
                let idx = if FAST {
                    dense::locate(&ph.offsets, &mut cursor, pos as u32, |s| {
                        if full { s.0 } else { s.1 }
                    })
                } else {
                    ph.offsets
                        .partition_point(|s| (if full { s.0 } else { s.1 }) <= pos as u32)
                        - 1
                };
                if !FILTERED {
                    hit(ph.offsets[idx].2, "");
                    continue;
                }
                hit(ph.offsets[idx].2, ph.aliases(idx, full));
            }
        }
        for (n, (p, v)) in self.delta.iter().enumerate() {
            if FAST && n % 256 == 0 && stale() {
                return Ok(false);
            }
            let Some(x) = v else {
                continue;
            };
            #[cfg(unix)]
            let p = if self.unix_names { &x.folded } else { p };
            let leaf = &p[leaf_offset(p)..];
            let hay = match q.mode {
                Mode::Literal => leaf,
                Mode::Pinyin => &x.full,
                Mode::Initials => &x.initials,
            };
            let aliases = if q.mode == Mode::Literal { "" } else { hay };
            if (!require_alias || !aliases.is_empty())
                && filters(p, leaf)
                && finder.find(hay.as_bytes()).is_some()
                && accept(p, leaf, aliases)
            {
                emit(None, &x.original);
            }
        }
        Ok(true)
    }
    pub fn snapshot(&self) -> Vec<&str> {
        let mut list: Vec<_> = self
            .order
            .iter()
            .copied()
            .filter(|id| !self.delta.contains_key(self.identity(*id)))
            .map(|id| self.original(id))
            .collect();
        list.extend(self.delta.values().flatten().map(|v| v.original.as_str()));
        list.sort_unstable();
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn q(term: &str, mode: Mode) -> Query {
        Query {
            mode,
            text: term.into(),
            kind: Default::default(),
            folder: String::new(),
            extension: String::new(),
        }
    }
    #[test]
    fn dense_display_order_shares_only_identical_collations() {
        let keys = (0..400)
            .rev()
            .map(|i| format!("a/report{i:03}\n"))
            .collect::<String>();
        let folded = Index::build(&keys, false).unwrap();
        assert!(folded.display_order.is_none());
        let mixed = format!("{keys}a/Report999");
        let mut windows = Index::build(&mixed, false).unwrap();
        assert!(windows.display_order.is_some());
        let query = q("report", Mode::Literal);
        for index in [
            &mut windows,
            &mut Index::build_native(&mixed, false).unwrap(),
        ] {
            if cfg!(unix) && index.unix_names {
                assert!(index.display_order.is_none());
            }
            index
                .change(Some("a/report000"), Some("a/REPORT0010"))
                .unwrap();
            let (count, rows) = index.candidates(&query, 40, || false).unwrap().unwrap();
            assert_eq!(count, 401);
            assert_eq!(&rows[..3], ["a/REPORT0010", "a/Report999", "a/report001"]);
            assert_eq!(rows, index.search(&query).unwrap()[..40]);
        }
    }
    #[test]
    fn input_validation() {
        for bad in [
            "x/../b", "../n", "/x", "a\\d", "x//c", "c:\\b", "ab\nAB", "x/./d",
        ] {
            assert!(Index::build(bad, false).is_err(), "{bad}");
        }
        let i = Index::build("n/show.txt", false).unwrap();
        for bad in ["", "x/x", "x\ny"] {
            assert!(i.search(&q(bad, Mode::Literal)).is_err());
        }
        assert!(i.search(&q("s", Mode::Initials)).is_err());
    }

    #[test]
    fn exact_scope_and_duplicate_hits() {
        let i = Index::build(
            "aa/file.txt\na/a/banana.txt\nab/banana.txt\na/BANANA.txt2\nabc.pdf",
            false,
        )
        .unwrap();
        let mut case = q("AN", Mode::Literal);
        case.folder = "A".to_string();
        case.extension = "tXt".to_string();
        assert_eq!(i.search(&case).unwrap(), ["a/a/banana.txt"]);
        assert!(i.search(&q("aa", Mode::Literal)).unwrap().is_empty());
        assert_eq!(i.search(&q("abc", Mode::Literal)).unwrap(), ["abc.pdf"]);
    }

    #[test]
    fn preserve_identity_and_reject_conflicts() {
        let mut i = Index::build("a/rose.md\nb/rose.md", false).unwrap();
        assert!(i.change(Some("a/rose.md"), Some("b/rose.md")).is_err());
        assert!(i.change(Some("gone"), None).is_err());
        assert!(i.change(Some("a/rose.md"), Some("../a")).is_err());
        let query = q("ROSE", Mode::Literal);
        assert_eq!(i.search(&query).unwrap(), ["a/rose.md", "b/rose.md"]);
        i.change(Some("A/rose.MD"), Some("a/ROSE.md")).unwrap();
        assert_eq!(i.search(&query).unwrap(), ["a/ROSE.md", "b/rose.md"]);
        i.change(Some("a/rose.md"), Some("c/rose.md")).unwrap();
        i.change(None, Some("a/Rose.md")).unwrap();
        assert_eq!(
            i.search(&query).unwrap(),
            ["a/Rose.md", "b/rose.md", "c/rose.md"]
        );
        i.change(Some("a/rose.md"), None).unwrap();
        assert_eq!(i.snapshot(), ["b/rose.md", "c/rose.md"]);
    }

    #[test]
    fn phonetics_work_across_updates_and_mixed_names() {
        let mut i = Index::build("d/春天1.txt\nd/海洋.pdf", true).unwrap();
        assert_eq!(
            i.search(&q("chuntian1", Mode::Pinyin)).unwrap(),
            ["d/春天1.txt"]
        );
        i.change(Some("d/春天1.txt"), Some("d/夏天2.MD")).unwrap();
        assert!(i.search(&q("ct", Mode::Initials)).unwrap().is_empty());
        assert_eq!(i.search(&q("xt2", Mode::Initials)).unwrap(), ["d/夏天2.MD"]);
        i.change(Some("d/夏天2.md"), None).unwrap();
        assert!(i.search(&q("xiatian", Mode::Pinyin)).unwrap().is_empty());
        assert_eq!(
            i.search(&q("haiyang", Mode::Pinyin)).unwrap(),
            ["d/海洋.pdf"]
        );
    }

    #[test]
    fn broad_substrings_match_linear_reference() {
        let data = (0..1937)
            .map(|i| {
                format!(
                    "x{}/z-{i:04}.{}\n",
                    i % 13,
                    if i % 5 == 0 { "jpg" } else { "txt" }
                )
            })
            .collect::<String>();
        let index = Index::build(&data, false).unwrap();
        for term in ["0", "z-0", "2", "7", "11", "jpg", "txt", "999", "20.", "XZ"] {
            let mut want: Vec<_> = data
                .lines()
                .filter(|p| p.rsplit('/').next().unwrap().contains(&term.to_lowercase()))
                .collect();
            want.sort_unstable();
            assert_eq!(index.search(&q(term, Mode::Literal)).unwrap(), want);
        }
    }
}
