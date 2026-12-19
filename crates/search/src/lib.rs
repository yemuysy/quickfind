//! Dependency-light literal and pinyin search core. Accept UTF-8 relative paths.
//! A query returns every matching original path once, in lexical order.
mod han;
mod index;
pub use han::{ALIAS_LIMIT, normalize as normalize_phonetic};
pub use index::{HitFilter, Index, Kind, Mode, Query};

#[cfg(test)]
mod tests {
    use super::*;
    fn check_single(i: &Index, mode: Mode, text: &str, path: &str) {
        let q = Query {
            mode,
            text: text.into(),
            kind: Default::default(),
            folder: String::new(),
            extension: String::new(),
        };
        assert_eq!(i.search(&q).unwrap(), [path]);
    }
    #[test]
    fn handoff_and_removal() {
        let mut i = Index::build("甲/重庆.txt\n乙/ABC.md", true).unwrap();
        check_single(&i, Mode::Pinyin, "CHONGqing", "甲/重庆.txt");
        i.change(Some("甲/重庆.txt"), Some("乙/银行.pdf")).unwrap();
        check_single(&i, Mode::Initials, "YH", "乙/银行.pdf");
        i.change(Some("乙/银行.pdf"), None).unwrap();
        assert_eq!(i.snapshot(), ["乙/ABC.md"]);
    }
    #[test]
    fn normalize_v_only_in_phonetic_mode() {
        let i = Index::build("foo/旅途.txt\nbar/ü.txt", true).unwrap();
        for s in ["lvtu", "LÜTU", "lu:tu"] {
            check_single(&i, Mode::Pinyin, s, "foo/旅途.txt");
        }
        check_single(&i, Mode::Literal, "ü", "bar/ü.txt");
    }
    #[test]
    fn aliases_are_bounded_and_duplicate_free() {
        let text = "长行重乐".repeat(25);
        let i = Index::build(&text, true).unwrap();
        assert_eq!(i.capped_entries(), 1);
        check_single(&i, Mode::Pinyin, "zhang", &text);
    }
}

#[test]
fn filter_before_paging() {
    let mut i = Index::build(
        "a/A.PDF\nb/A.mp4\nc/A.png\nd/A.RS\ne/A.zip\nf/A.mp3\ng/A.lnk\nh/A.blob",
        true,
    )
    .unwrap();
    for kind in [
        Kind::Document,
        Kind::Picture,
        Kind::Audio,
        Kind::Video,
        Kind::Code,
        Kind::Archive,
        Kind::App,
        Kind::Other,
    ] {
        let q = Query {
            kind,
            text: String::new(),
            mode: Mode::Literal,
            folder: String::new(),
            extension: String::new(),
        };
        assert_eq!(i.candidates(&q, 40, || false).unwrap().unwrap().0, 1);
    }
    i.change(Some("a/A.PDF"), Some("a/B.png")).unwrap();
    let q = Query {
        kind: Kind::Picture,
        text: "".into(),
        mode: Mode::Literal,
        folder: String::new(),
        extension: "PNG".into(),
    };
    assert_eq!(
        i.candidates(&q, 1, || false).unwrap().unwrap(),
        (2, vec!["a/B.png"])
    );
}
