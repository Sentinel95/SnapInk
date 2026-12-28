//! Compact the attributed CC-CEDICT data at build time. Do not compile the
//! Chinese source dictionary or pronunciation guides into the application.
use std::{collections::BTreeMap, fs, path::Path};

fn gloss(s: &str) -> Option<(i32, &str)> {
    let mut best = None;
    for (rank, raw) in s.split('/').filter(|s| !s.is_empty()).enumerate() {
        let mut t = raw.trim();
        let annotation = t.starts_with('(');
        while let Some(rest) = t.strip_prefix('(').and_then(|s| s.split_once(')')) {
            t = rest.1.trim_start();
        }
        if [
            "CL:",
            "see ",
            "variant of ",
            "old variant",
            "archaic variant",
            "also written",
            "surname ",
            "abbr. ",
            "used in ",
            "alternative form",
            "classifier for ",
            "also pr.",
            "Taiwan pr.",
        ]
        .iter()
        .any(|p| t.starts_with(p))
        {
            continue;
        }
        t = t.split([';', ',', '(', '[']).next()?.trim();
        t = t.strip_prefix("to ").unwrap_or(t);
        if t.is_empty()
            || t.len() > 46
            || !t.chars().any(|c| c.is_ascii_alphabetic())
            || t.chars().any(|c| c as u32 >= 0x3000)
            || t.ends_with(" of")
        {
            continue;
        }
        let cost = rank as i32 * 4
            + t.len() as i32 / 4
            + if annotation { 5 } else { 0 }
            + if t.starts_with(char::is_uppercase) {
                6
            } else {
                0
            };
        if best.is_none_or(|(c, _)| cost < c) {
            best = Some((cost, t));
        }
    }
    best
}

pub fn generate(out: &Path) {
    println!("cargo:rerun-if-changed=src/lexicon_build.rs");
    println!("cargo:rerun-if-changed=models/cedict.txt");
    let contents = fs::read_to_string("models/cedict.txt").unwrap();
    let mut d = BTreeMap::new();
    let mut aliases = BTreeMap::new();
    for line in contents.lines().filter(|l| !l.starts_with('#')) {
        let Some((keys, rest)) = line.split_once(" [") else {
            continue;
        };
        let Some((trad, simp)) = keys.split_once(' ') else {
            continue;
        };
        if simp != trad && simp.chars().count() == 1 && trad.chars().count() == 1 {
            aliases.insert(trad, simp);
        }
        if simp.len() > 48 {
            continue;
        }
        let Some((_, senses)) = rest.split_once("] /") else {
            continue;
        };
        let Some((score, word)) = gloss(senses) else {
            continue;
        };
        for key in [simp, trad] {
            if d.get(key).is_none_or(|&(old, _)| score < old) {
                d.insert(key, (score, word));
            }
        }
    }
    assert!(d.len() > 100_000, "CC-CEDICT data missing or incomplete");
    let mut data = String::new();
    for (key, (_, word)) in d {
        data.push_str(key);
        data.push('\t');
        data.push_str(word);
        data.push('\n');
    }
    fs::write(out.join("zh-words.tsv"), data).unwrap();
    fs::write(
        out.join("zh-alias.txt"),
        aliases
            .into_iter()
            .map(|(a, b)| format!("{a}{b}\n"))
            .collect::<String>(),
    )
    .unwrap();
}
