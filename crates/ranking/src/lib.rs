//! Rank the existing result set. No new hits, cancellations or filename exclusions.
use pinyin::{ToPinyin, ToPinyinMulti};
use quickfind_search::{Index, Mode, Query};
use std::collections::HashMap;

/// Small hand-authored list of common readings. No file, query or user-specific rules.
pub const COMMON: &[(&str, &str)] = &[
    ("银行", "yin hang"),
    ("行业", "hang ye"),
    ("行业协会", "hang ye xie hui"),
    ("行走", "xing zou"),
    ("行为", "xing wei"),
    ("旅行", "lv xing"),
    ("航行", "hang xing"),
    ("重庆", "chong qing"),
    ("重新", "chong xin"),
    ("重复", "chong fu"),
    ("重大", "zhong da"),
    ("重量", "zhong liang"),
    ("重负", "zhong fu"),
    ("音乐", "yin yue"),
    ("乐器", "yue qi"),
    ("快乐", "kuai le"),
    ("乐观", "le guan"),
    ("长沙", "chang sha"),
    ("长度", "chang du"),
    ("长大", "zhang da"),
    ("长达", "chang da"),
    ("成长", "cheng zhang"),
    ("增长", "zeng zhang"),
    ("校长", "xiao zhang"),
    ("厦门", "xia men"),
    ("大厦", "da sha"),
    ("还款", "huan kuan"),
    ("还书", "huan shu"),
    ("还有", "hai you"),
    ("收藏", "shou cang"),
    ("隐藏", "yin cang"),
    ("西藏", "xi zang"),
    ("朝代", "chao dai"),
    ("朝霞", "zhao xia"),
    ("曾经", "ceng jing"),
    ("和面", "huo mian"),
    ("和谐", "he xie"),
    ("地铁", "di tie"),
    ("调度", "diao du"),
    ("调查", "diao cha"),
    ("调整", "tiao zheng"),
    ("编号", "bian hao"),
    ("处理", "chu li"),
];

struct Rule {
    word: String,
    full: String,
    initials: String,
}
pub struct Ranker {
    by_first: HashMap<char, Vec<Rule>>,
}
pub struct Ranked<'a> {
    pub paths: Vec<&'a str>,
    pub preferred: usize,
}

fn norm(s: &str) -> String {
    s.to_lowercase().replace("u:", "v").replace('ü', "v")
}
impl Ranker {
    pub fn new(rules: &[(&str, &str)]) -> Result<Self, String> {
        let mut by_first = HashMap::<char, Vec<Rule>>::new();
        for &(word, spoken) in rules {
            let parts = spoken
                .split_ascii_whitespace()
                .map(norm)
                .collect::<Vec<_>>();
            if word.is_empty()
                || word.chars().count() != parts.len()
                || !word.chars().zip(&parts).all(|(ch, p)| {
                    ch.to_pinyin_multi()
                        .is_some_and(|a| a.into_iter().any(|v| norm(v.plain()) == *p))
                })
            {
                return Err(format!(
                    "读音规则无效 / Invalid pronunciation rule · {word}"
                ));
            }
            let group = by_first.entry(word.chars().next().unwrap()).or_default();
            if group.iter().any(|r| r.word == word) {
                return Err(format!("重复词条 / Duplicate entry · {word}"));
            }
            group.push(Rule {
                word: word.into(),
                full: parts.concat(),
                initials: parts.iter().filter_map(|s| s.chars().next()).collect(),
            });
        }
        for group in by_first.values_mut() {
            group.sort_by_key(|r| std::cmp::Reverse(r.word.len()));
        }
        Ok(Self { by_first })
    }

    fn primary(&self, name: &str, initials: bool, result: &mut String) {
        result.clear();
        let leaf = name.rsplit('/').next().unwrap();
        let mut rest = leaf.rsplit_once('.').map_or(leaf, |(base, _)| base);
        while let Some(ch) = rest.chars().next() {
            if let Some(rule) = self
                .by_first
                .get(&ch)
                .and_then(|g| g.iter().find(|r| rest.starts_with(&r.word)))
            {
                result.push_str(if initials { &rule.initials } else { &rule.full });
                rest = &rest[rule.word.len()..];
                continue;
            }
            if let Some(p) = ch.to_pinyin() {
                let text = p.plain();
                if initials {
                    if let Some(c) = text.chars().next() {
                        result.push(c);
                    }
                } else if text.contains('ü') {
                    result.push_str(&text.replace('ü', "v"));
                } else {
                    result.push_str(text);
                }
            } else {
                result.extend(ch.to_lowercase());
            }
            rest = &rest[ch.len_utf8()..];
        }
    }
    pub fn search<'a>(&self, idx: &'a Index, query: &Query) -> Result<Ranked<'a>, String> {
        let mut paths = idx.search(query)?;
        if query.mode == Mode::Literal || paths.is_empty() {
            return Ok(Ranked {
                preferred: paths.len(),
                paths,
            });
        }
        let needle = norm(&query.text);
        let mut scratch = String::new();
        let mut fallback = Vec::new();
        paths.retain(|path| {
            self.primary(path, query.mode == Mode::Initials, &mut scratch);
            let primary = scratch.contains(&needle);
            if !primary {
                fallback.push(*path);
            }
            primary
        });
        let preferred = paths.len();
        paths.extend(fallback);
        Ok(Ranked { paths, preferred })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn q(text: &str, mode: Mode) -> Query {
        Query {
            mode,
            text: text.into(),
            kind: Default::default(),
            folder: String::new(),
            extension: String::new(),
        }
    }
    #[test]
    fn policy() {
        assert!(Ranker::new(&[("银行", "yin hello")]).is_err());
        assert!(Ranker::new(&[("银行", "yin hang"), ("银行", "yin xing")]).is_err());
        let mut s = String::new();
        Ranker::new(&[("长", "chang"), ("长大", "zhang da")])
            .unwrap()
            .primary("x/长大20.md", false, &mut s);
        assert_eq!(s, "zhangda20");
    }
    #[test]
    fn fallback_and_update() {
        let r = Ranker::new(COMMON).unwrap();
        let mut i = Index::build("a/银行.txt\nb/银杏.txt", true).unwrap();
        let v = r.search(&i, &q("yx", Mode::Initials)).unwrap();
        assert_eq!(v.paths, ["b/银杏.txt", "a/银行.txt"]);
        assert_eq!(v.preferred, 1);
        i.change(Some("b/银杏.txt"), None).unwrap();
        let v = r.search(&i, &q("yinxing", Mode::Pinyin)).unwrap();
        assert_eq!(v.paths, ["a/银行.txt"]);
        assert_eq!(v.preferred, 0);
    }
    #[test]
    fn filters_and_case() {
        let r = Ranker::new(COMMON).unwrap();
        let i = Index::build("a/API旅行.csv\nb/API旅行.pdf", true).unwrap();
        let mut query = q("apiLÜXING", Mode::Pinyin);
        query.extension = "CSV".into();
        let v = r.search(&i, &query).unwrap();
        assert_eq!(v.paths, ["a/API旅行.csv"]);
        assert_eq!(v.preferred, 1);
        let l = q("API", Mode::Literal);
        assert_eq!(r.search(&i, &l).unwrap().paths, i.search(&l).unwrap());
    }
}

mod page;
pub use page::Page;
