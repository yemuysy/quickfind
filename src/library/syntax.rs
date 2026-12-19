//! Search syntax is interpreted against the existing index only. A path never
//! grants access, reads the filesystem, or changes the selected roots.
use super::{Kind, Mode, Parents, Query, R};

pub(super) struct Plan {
    mode: Mode,
    kind: Kind,
    files_only: bool,
    extensions: Vec<String>,
    without_ext: Vec<String>,
    first: String,
    words: Vec<Term>,
    pub(super) require_alias: bool,
    scope: Option<Scope>,
}

struct Term {
    original: String,
    spelling: Option<String>,
    exclude: bool,
}
impl Term {
    fn new(original: String, exclude: bool, mode: Mode) -> Self {
        let spelling = (mode != Mode::Literal
            && (original.contains('ü') || original.contains("u:")))
        .then(|| quickfind_search::normalize_phonetic(&original));
        Self {
            original,
            spelling,
            exclude,
        }
    }
}

struct Scope {
    component: String,
    raw: bool,
    exclude: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Directory {
    Unknown,
    All,
    None,
    CheckLeaf,
}

fn tokens(input: &str) -> R<Vec<(String, bool, bool)>> {
    let mut parts = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        let negative = chars.next_if_eq(&'!').is_some();
        let literal = chars.peek() == Some(&'"');
        let mut word = String::new();
        let mut quoted = false;
        for c in chars.by_ref() {
            if c == '"' {
                quoted = !quoted
            } else if !quoted && c.is_whitespace() {
                break;
            } else {
                word.push(c)
            }
        }
        if quoted {
            return Err("queryQuote");
        }
        if word.is_empty() || parts.len() >= 32 {
            return Err("querySyntax");
        }
        parts.push((word.to_lowercase(), negative, literal));
    }
    Ok(parts)
}
fn kind(value: &str) -> R<Kind> {
    Ok(match value {
        "all" | "全部" => Kind::All,
        "folder" | "folders" | "dir" | "文件夹" => Kind::Folder,
        "document" | "documents" | "doc" | "文档" | "文稿" => Kind::Document,
        "picture" | "image" | "img" | "图片" => Kind::Picture,
        "video" | "视频" => Kind::Video,
        "audio" | "music" | "音频" => Kind::Audio,
        "archive" | "zip" | "压缩包" => Kind::Archive,
        "code" | "代码" => Kind::Code,
        "app" | "program" | "应用" | "程序" => Kind::App,
        "other" | "其他" => Kind::Other,
        _ => return Err("queryType"),
    })
}
impl Plan {
    pub(super) fn parse(input: &str, mode: Mode, (ext, visible): (String, Kind)) -> R<Self> {
        if input.len() > 1024 || ext.len() > 128 || input.contains(['\r', '\n', '\0']) {
            return Err("term");
        }
        if input.trim().is_empty() && visible == Kind::All && ext.is_empty() {
            return Err("term");
        }
        let mut plan = Self {
            mode,
            kind: visible,
            files_only: false,
            extensions: vec![],
            without_ext: vec![],
            first: String::new(),
            words: vec![],
            require_alias: false,
            scope: None,
        };
        if !ext.is_empty() {
            plan.files_only = true;
            plan.extensions.push(ext.to_lowercase());
        }
        let input = input.trim();
        let mut inline_filter = false;
        // Bypass tokenization and extra allocations on the common name-only route.
        if !input.contains(['!', '"', ':', '/', '\\']) && !input.contains(char::is_whitespace) {
            plan.first = input.to_lowercase();
        } else {
            for (word, negative, literal) in tokens(input)? {
                let mut text = word.as_str();
                if !literal {
                    if let Some(list) = text.strip_prefix("ext:") {
                        inline_filter = true;
                        plan.add_extensions(list, negative)?;
                        continue;
                    }
                    if let Some(value) = text.strip_prefix("type:") {
                        inline_filter = true;
                        if negative {
                            return Err("queryType");
                        }
                        if matches!(value, "file" | "files" | "文件") {
                            plan.files_only = true
                        } else {
                            plan.add_kind(kind(value)?)?
                        }
                        continue;
                    }
                    if let Some(value) = text.strip_prefix("file:") {
                        inline_filter = true;
                        if negative {
                            return Err("querySyntax");
                        }
                        plan.files_only = true;
                        text = value;
                    } else if let Some(value) = text.strip_prefix("folder:") {
                        inline_filter = true;
                        if negative {
                            return Err("querySyntax");
                        }
                        plan.add_kind(Kind::Folder)?;
                        text = value;
                    }
                }
                if text.contains('/')
                    || (cfg!(windows) && text.contains('\\'))
                    || (!literal && text.starts_with("path:"))
                {
                    let path = text.strip_prefix("path:");
                    let normalized = super::display_path(path.unwrap_or(text));
                    let component = normalized.trim_matches('/');
                    if component.is_empty()
                        || normalized.starts_with("//")
                        || component.split('/').any(|p| matches!(p, "" | "." | ".."))
                        || plan.scope.is_some()
                    {
                        return Err("queryPath");
                    }
                    plan.scope = Some(Scope {
                        component: format!("/{component}/"),
                        raw: path.is_none() && !normalized.ends_with('/'),
                        exclude: negative,
                    });
                    continue;
                }
                if text.is_empty() {
                    continue;
                }
                if !negative && plan.first.is_empty() {
                    plan.first = text.to_owned()
                } else {
                    plan.words.push(Term::new(text.to_owned(), negative, mode))
                }
            }
        }
        if inline_filter && plan.kind == Kind::Folder && plan.files_only {
            return Err("queryConflict");
        }
        if inline_filter && !plan.extensions.is_empty() {
            plan.extensions
                .retain(|e| !plan.without_ext.contains(e) && plan.kind.matches(&format!("x.{e}")));
            if plan.extensions.is_empty() {
                return Err("queryConflict");
            }
        }
        if plan.first.is_empty() && plan.words.is_empty() {
            plan.mode = Mode::Literal
        } else if mode != Mode::Literal && plan.words.iter().any(|t| !t.exclude) {
            // Any positive token may be the phonetic part. Do not let the first
            // token (e.g. a literal extension) suppress the other matches.
            plan.require_alias = true;
            plan.words
                .push(Term::new(std::mem::take(&mut plan.first), false, mode));
        }
        Ok(plan)
    }
    fn add_kind(&mut self, value: Kind) -> R<()> {
        if value != Kind::All {
            if self.kind != Kind::All && self.kind != value {
                return Err("queryConflict");
            }
            self.kind = value;
        }
        Ok(())
    }
    fn add_extensions(&mut self, list: &str, negative: bool) -> R<()> {
        let mut set = Vec::new();
        for value in list.split([';', ',']) {
            let ext = value.strip_prefix('.').unwrap_or(value);
            if ext.is_empty()
                || ext.len() > 128
                || ext.contains([':', '/', '\\', '.'])
                || ext.contains(char::is_whitespace)
            {
                return Err("queryExt");
            }
            set.push(ext.to_owned())
        }
        if negative {
            self.without_ext.extend(set)
        } else {
            self.files_only = true;
            if self.extensions.is_empty() {
                self.extensions = set
            } else {
                self.extensions.retain(|e| set.contains(e));
                if self.extensions.is_empty() {
                    return Err("queryConflict");
                }
            }
        }
        Ok(())
    }
    pub(super) fn query(&self, folder: bool) -> Option<Query> {
        if (!folder && self.kind == Kind::Folder)
            || (folder && (self.files_only || !matches!(self.kind, Kind::All | Kind::Folder)))
        {
            return None;
        }
        Some(Query {
            text: self.first.clone(),
            mode: self.mode,
            kind: if folder { Kind::Folder } else { self.kind },
            folder: String::new(),
            extension: if self.extensions.len() == 1 {
                self.extensions[0].clone()
            } else {
                String::new()
            },
        })
    }
    pub(super) fn needs_filter(&self) -> bool {
        (self.first.is_empty() && self.extensions.is_empty() && self.kind == Kind::All)
            || self.scope.is_some()
            || !self.words.is_empty()
            || self.extensions.len() > 1
            || !self.without_ext.is_empty()
    }
    pub(super) fn path_cache(&self, len: usize) -> Vec<Directory> {
        if self.scope.is_some() {
            vec![Directory::Unknown; len]
        } else {
            Vec::new()
        }
    }
    pub(super) fn accepts(
        &self,
        parents: &Parents,
        cache: &mut [Directory],
        key: &str,
        leaf: &str,
        aliases: &str,
        folder: bool,
    ) -> bool {
        if self.require_alias && aliases.is_empty() {
            return false;
        }
        if !folder && (self.extensions.len() > 1 || !self.without_ext.is_empty()) {
            let ext = leaf.rsplit_once('.').map_or("", |(_, e)| e);
            if self.without_ext.iter().any(|e| e == ext)
                || (self.extensions.len() > 1 && !self.extensions.iter().any(|e| e == ext))
            {
                return false;
            }
        }
        let mut phonetic = false;
        for term in &self.words {
            let by_alias = !aliases.is_empty()
                && aliases.contains(term.spelling.as_ref().unwrap_or(&term.original));
            if (by_alias || leaf.contains(&term.original)) == term.exclude {
                return false;
            }
            phonetic |= by_alias;
        }
        if self.require_alias && !phonetic {
            return false;
        }
        let Some(scope) = &self.scope else {
            return true;
        };
        let Some(i) = key
            .split_once('/')
            .and_then(|(id, _)| usize::from_str_radix(id, 16).ok())
        else {
            return false;
        };
        let Some(state) = cache.get_mut(i) else {
            return false;
        };
        if matches!(state, Directory::Unknown) {
            let Some(path) = parents.paths[i].to_str() else {
                return false;
            };
            let normalized = super::display_path(path).to_lowercase();
            let hay = format!("/{}/", normalized.trim_matches('/'));
            *state = if hay.contains(&scope.component) {
                Directory::All
            } else if scope.raw
                && scope
                    .component
                    .trim_end_matches('/')
                    .rsplit_once('/')
                    .is_some_and(|(dir, _)| hay.ends_with(&format!("{dir}/")))
            {
                Directory::CheckLeaf
            } else {
                Directory::None
            };
        }
        let found = matches!(state, Directory::All)
            || (matches!(state, Directory::CheckLeaf)
                && scope.component.trim_end_matches('/').rsplit('/').next() == Some(leaf));
        found != scope.exclude
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Library, Names};
    use quickfind_ranking::{Ranker, COMMON};
    use quickfind_search::Index;
    use std::path::Path;

    fn fixture() -> Library {
        let mut names = Names::default();
        let mut parents = Parents::default();
        for (dir, items) in [
            (
                "D:/Client Files/工作",
                &[
                    "项目计划.pdf",
                    "项目计划 旧版.PDF",
                    "Meeting Notes.md",
                    "!important.txt",
                    "Meeting rough Notes.pdf",
                ][..],
            ),
            (
                "D:/Client Files/工作室",
                &["项目计划.pdf", "Meeting Notes.pdf"][..],
            ),
            ("D:/其他", &["项目计划.txt", "Meeting Notes.docx"][..]),
        ] {
            let id = parents.intern(Path::new(dir)).unwrap();
            for item in items {
                assert!(names.push(id, item, false));
            }
            assert!(names.push(id, "项目计划.pdf", true));
        }
        Library {
            roots: vec![],
            parents,
            stats: names.stats,
            edits: 0,
            files: Index::build(&names.files, true).unwrap(),
            folders: Index::build(&names.folders, true).unwrap(),
            ranker: Ranker::new(COMMON).unwrap(),
        }
    }
    #[test]
    fn intersections_paths_and_phrases() {
        let db = fixture();
        for (text, n) in [
            ("type:file", 9),
            ("file:项目", 4),
            ("folder: 项目", 3),
            ("type:文件夹", 3),
            ("type:doc ext:PDF;md !旧版", 5),
            ("ext:.PDF !ext:md", 5),
            ("项目 计划 !旧版 type:file", 3),
            (r#""Meeting Notes" !ext:docx"#, 2),
            ("Notes Meeting", 4),
            (r#""!important""#, 1),
            ("!Meeting file:", 5),
            ("path:工作 type:file", 5),
            ("!path:工作 file:", 4),
            (r#"path:"D:/Client Files/工作" ext:pdf !旧"#, 2),
            (r#""D:/Client Files/工作/Meeting Notes.md""#, 1),
            (r#""D:/Client Files/工作/" !旧版 type:file"#, 4),
            #[cfg(windows)]
            (r#"path:"D:\Client Files\工作" ext:pdf !旧"#, 2),
            #[cfg(windows)]
            (r#""D:\Client Files\工作\Meeting Notes.md""#, 1),
            #[cfg(windows)]
            (r#""D:\Client Files\工作\" !旧版 type:file"#, 4),
            ("path:其他 ext:docx,txt", 2),
            ("path:absent", 0),
            ("type:视频", 0),
        ] {
            let page = db
                .search(
                    text.into(),
                    Mode::Literal,
                    (String::new(), Kind::All),
                    0,
                    || false,
                )
                .unwrap();
            assert_eq!(page.total, n, "{text}");
            if text.contains("type:file") {
                assert!(page.folders.iter().all(|f| !*f))
            }
        }
        let p = db
            .search(
                "ext:pdf;docx".into(),
                Mode::Literal,
                ("DOCX".into(), Kind::Document),
                0,
                || false,
            )
            .unwrap();
        assert_eq!(p.rows, ["D:/其他/Meeting Notes.docx"]);
    }
    #[test]
    fn phonetic_filters_and_edits() {
        let mut db = fixture();
        let search = |db: &Library, mode, text: &str| {
            db.search(text.into(), mode, (String::new(), Kind::All), 0, || false)
                .unwrap()
        };
        assert_eq!(
            search(&db, Mode::Initials, "xmjh pdf !旧版 ext:pdf").total,
            2
        );
        assert_eq!(
            search(&db, Mode::Pinyin, "xiangmu jihua !旧版 ext:pdf").total,
            2
        );
        assert_eq!(search(&db, Mode::Pinyin, "ext:txt").total, 2);
        db.files
            .change(
                Some("00000/项目计划.pdf"),
                Some("00002/项目计划 第二版.PDF"),
            )
            .unwrap();
        assert_eq!(
            search(&db, Mode::Initials, "xm jh path:其他 ext:pdf").rows,
            ["D:/其他/项目计划 第二版.PDF"]
        );
        assert_eq!(
            search(&db, Mode::Literal, "计划 !旧版 path:工作 ext:pdf").total,
            0
        );
    }
    #[test]
    fn invalid_input_and_conflicts() {
        for (text, kind, code) in [
            ("\"Incomplete", Kind::All, "queryQuote"),
            ("type:???", Kind::All, "queryType"),
            ("ext:pdf;", Kind::All, "queryExt"),
            ("folder: ext:pdf", Kind::All, "queryConflict"),
            ("type:image", Kind::Document, "queryConflict"),
            ("path:../private", Kind::All, "queryPath"),
            ("!", Kind::All, "querySyntax"),
            ("ext:md !ext:md", Kind::All, "queryConflict"),
        ] {
            assert_eq!(
                Plan::parse(text, Mode::Literal, (String::new(), kind)).err(),
                Some(code)
            );
        }
    }
    #[test]
    fn counts_and_cancellation_precede_paging() {
        let mut db = fixture();
        db.files = Index::build(
            &(0..1000)
                .map(|i| {
                    format!(
                        "00000/meeting {i:04} {}.md",
                        if i % 2 == 0 { "keep" } else { "skip" }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
            true,
        )
        .unwrap();
        let find = |start, stop| {
            db.search(
                "meeting !skip ext:md path:工作".into(),
                Mode::Literal,
                (String::new(), Kind::All),
                start,
                stop,
            )
        };
        let p = find(480, || false).unwrap();
        assert_eq!((p.total, p.rows.len()), (500, 20));
        assert!(p.rows[0].ends_with("0960 keep.md"));
        assert!(p.rows.last().unwrap().ends_with("0998 keep.md"));
        let mut calls = 0;
        assert!(matches!(
            db.search(
                "meeting !skip ext:md path:工作".into(),
                Mode::Literal,
                (String::new(), Kind::All),
                0,
                || {
                    calls += 1;
                    calls > 2
                }
            ),
            Err("stale")
        ));
    }

    #[test]
    fn phonetic_and_filename_terms_intersect_in_either_order() {
        let mut db = fixture();
        let search = |db: &Library, mode, text: &str| {
            db.search(text.into(), mode, (String::new(), Kind::All), 0, || false)
                .unwrap()
                .rows
        };
        let compare = |db: &Library, mode, a: &str, b: &str, n| {
            let left = search(db, mode, a);
            let right = search(db, mode, b);
            assert_eq!(left.len(), n, "{a}");
            assert_eq!(left, right, "{a} / {b}");
        };
        compare(
            &db,
            Mode::Initials,
            "xmjh pdf !旧版 file:",
            "pdf xmjh !旧版 file:",
            2,
        );
        compare(
            &db,
            Mode::Pinyin,
            "jihua 项目 ext:pdf",
            "项目 jihua ext:pdf",
            3,
        );
        assert_eq!(search(&db, Mode::Initials, "!xmjh ext:pdf").len(), 2);
        // Compound aliases normalize the same ü / u: / v forms as single queries.
        db.files.change(None, Some("00001/旅行指南.pdf")).unwrap();
        compare(&db, Mode::Pinyin, "lüxing zhinan", "zhinan lu:xing", 1);
        compare(&db, Mode::Pinyin, "zhinan lvxing", "旅行 zhinan", 1);
        assert!(search(&db, Mode::Pinyin, "zhinan !lüxing").is_empty());
        assert!(search(&db, Mode::Initials, "!lxzn path:工作室 ext:pdf")
            .iter()
            .all(|p| !p.contains("旅行")));
    }

    #[test]
    fn empty_result_external_filters_and_malformed_tokens() {
        let db = fixture();
        let search = |text: &str, ext: &str, kind| {
            db.search(text.into(), Mode::Literal, (ext.into(), kind), 0, || false)
        };
        for text in ["absent", "path:unknown !draft", "type:视频", "会议 !会议"] {
            let p = search(text, "", Kind::All).unwrap();
            assert_eq!(p.total, 0);
            assert!(p.rows.is_empty() && p.folders.is_empty());
        }
        for (text, code) in [
            (r#"path:"""#, "queryPath"),
            ("path:a path:b", "queryPath"),
            ("ext:png/pdf", "queryExt"),
            ("type:doc/zip", "queryType"),
            ("ext:md !ext:.MD", "queryConflict"),
        ] {
            assert_eq!(search(text, "", Kind::All).err(), Some(code), "{text}");
        }
        assert_eq!(search("", "pdf", Kind::Folder).unwrap().total, 0);
        assert_eq!(search("report", "pdf", Kind::Picture).unwrap().total, 0);
        assert_eq!(search("folder: !ext:pdf", "", Kind::All).unwrap().total, 3);
        assert_eq!(
            search(&"word ".repeat(33), "", Kind::All).err(),
            Some("querySyntax")
        );
        assert!(search(&"word ".repeat(32), "", Kind::All).is_ok());
        assert_eq!(search(&"a".repeat(1025), "", Kind::All).err(), Some("term"));
    }
}
