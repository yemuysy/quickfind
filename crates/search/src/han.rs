//! Spelling aliases are generated from a licensed Rust dependency only.
//! This is recall-oriented, not a lexical ranking or word segmentation model.
use pinyin::ToPinyinMulti;
use std::collections::HashMap;

/// Per stem limit, applied independently to plain spellings and initials.
pub const ALIAS_LIMIT: usize = 16;

#[derive(Default)]
pub struct Han {
    syllables: HashMap<char, (Vec<String>, Vec<String>)>,
    pub capped: usize,
}

pub fn normalize(input: &str) -> String {
    input.replace("u:", "v").replace('ü', "v")
}

fn words(c: char) -> (Vec<String>, Vec<String>) {
    let mut plain = Vec::new();
    let mut initials = Vec::new();
    if let Some(readings) = c.to_pinyin_multi() {
        for p in readings {
            let full = normalize(p.plain());
            if !full.is_empty() && !plain.contains(&full) {
                let first = full.chars().next().unwrap().to_string();
                plain.push(full);
                if !initials.contains(&first) {
                    initials.push(first);
                }
            }
        }
    }
    (plain, initials)
}

fn extend(paths: &mut Vec<String>, readings: &[String]) -> bool {
    let base = paths.len();
    let capped = base.saturating_mul(readings.len()) > ALIAS_LIMIT;
    'expand: for spelling in &readings[1..] {
        for i in 0..base {
            if paths.len() == ALIAS_LIMIT {
                break 'expand;
            }
            let mut alt = paths[i].clone();
            alt.push_str(spelling);
            paths.push(alt);
        }
    }
    for v in &mut paths[..base] {
        v.push_str(&readings[0]);
    }
    capped
}
fn write_strands(out: &mut String, paths: &[String]) {
    for (n, v) in paths.iter().enumerate() {
        if n > 0 {
            out.push('\n');
        }
        out.push_str(v);
    }
}

impl Han {
    pub fn append(
        &mut self,
        stem: &str,
        full: &mut String,
        initials: &mut String,
    ) -> Result<bool, String> {
        if stem.is_ascii() {
            return Ok(false);
        }
        // Prevent oversized temporary products on malformed, non-filesystem input.
        if stem.len() > 4096 {
            return Err("文件名太长 / Filename too long".into());
        }
        let mut all = vec![String::new()];
        let mut first = vec![String::new()];
        let mut phonetic = false;
        let mut truncated = false;
        for c in stem.chars() {
            if !c.is_ascii() {
                let (syl, ini) = self.syllables.entry(c).or_insert_with(|| words(c));
                if !syl.is_empty() {
                    phonetic = true;
                    truncated |= extend(&mut all, syl);
                    truncated |= extend(&mut first, ini);
                    continue;
                }
            }
            for s in all.iter_mut().chain(&mut first) {
                s.push(c);
            }
        }
        if !phonetic {
            return Ok(false);
        }
        self.capped += usize::from(truncated);
        write_strands(full, &all);
        write_strands(initials, &first);
        Ok(true)
    }
}
