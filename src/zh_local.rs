//! Deterministic phrase segmentation. All data is embedded and only loaded
//! when the dashboard translation button is used.
use std::{collections::HashMap, sync::OnceLock};
type Words = HashMap<&'static str, (&'static str, i32)>;
struct Data {
    words: Words,
    alias: HashMap<char, char>,
}
fn data() -> &'static Data {
    static D: OnceLock<Data> = OnceLock::new();
    D.get_or_init(|| {
        let mut words = Words::with_capacity(200_000);
        let files = [
            (include_str!(concat!(env!("OUT_DIR"), "/zh-words.tsv")), 0),
            (include_str!("../models/zh-core.tsv"), 3),
            (include_str!("../models/zh-ui.tsv"), 5),
        ];
        for (text, weight) in files {
            for line in text.lines() {
                if let Some((key, value)) = line.trim().split_once('\t') {
                    words.insert(key, (value, weight));
                }
            }
        }
        let alias = include_str!(concat!(env!("OUT_DIR"), "/zh-alias.txt"))
            .lines()
            .filter_map(|s| {
                let mut c = s.chars();
                Some((c.next()?, c.next()?))
            })
            .collect();
        Data { words, alias }
    })
}

fn han(c: char) -> bool {
    matches!(c,'\u{3400}'..='\u{9fff}'|'\u{f900}'..='\u{faff}'|'\u{20000}'..='\u{2ffff}')
}
fn split(source: &str, d: &Data) -> Option<Vec<(String, String)>> {
    let mut offsets: Vec<_> = source.char_indices().map(|(i, _)| i).collect();
    let n = offsets.len();
    offsets.push(source.len());
    let mut best = vec![None; n + 1];
    best[n] = Some((0, n, ""));
    for i in (0..n).rev() {
        let c = source[offsets[i]..].chars().next()?;
        if !han(c) {
            let mut j = i + 1;
            if c.is_ascii_alphanumeric() {
                // Preserve embedded version numbers, filenames and error codes.
                while j < n {
                    let byte = source.as_bytes()[offsets[j]];
                    if byte.is_ascii_alphanumeric()
                        || (b"-._/:@".contains(&byte)
                            && j + 1 < n
                            && source.as_bytes()[offsets[j + 1]].is_ascii_alphanumeric())
                    {
                        j += 1;
                    } else {
                        break;
                    }
                }
            }
            let value = &source[offsets[i]..offsets[j]];
            if let Some((cost, _, _)) = best[j] {
                best[i] = Some((cost, j, value));
            }
            continue;
        }
        for j in i + 1..=(i + 32).min(n) {
            let Some((cost, _, _)) = best[j] else {
                continue;
            };
            let key = &source[offsets[i]..offsets[j]];
            if let Some(&(word, weight)) = d.words.get(key) {
                // A standalone question like 有空吗 supplies its own subject.
                // Inside a longer question let the grammar handle 吗 instead.
                if word.ends_with('?')
                    && key.ends_with('吗')
                    && j - i > 1
                    && i > 0
                    && source[..offsets[i]].ends_with(han)
                {
                    continue;
                }
                // Prefer longer phrases and UI-specific terms over isolated characters.
                let cost = cost
                    + if weight == 0 {
                        18
                    } else {
                        12 - weight - (j - i).min(5) as i32 * weight / 2
                    };
                if best[i].is_none_or(|(old, _, _)| cost <= old) {
                    best[i] = Some((cost, j, word));
                }
            }
        }
    }
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < n {
        let (_, j, word) = best[i]?;
        let key = &source[offsets[i]..offsets[j]];
        if !key.trim().is_empty() {
            tokens.push((key.to_owned(), word.to_owned()));
        }
        i = j;
    }
    Some(tokens)
}
pub fn translate(text: &str) -> String {
    let text = text.trim();
    if !text.chars().any(han) || text.len() > 8192 {
        return text.to_owned();
    }
    let d = data();
    if let Some(&(value, 5)) = d.words.get(text) {
        return value.to_owned();
    }
    let mut normalized = String::new();
    let mut prev = false;
    for c in text.chars() {
        let c = match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap(),
            _ => *d.alias.get(&c).unwrap_or(&c),
        };
        if c.is_whitespace() && prev {
            continue;
        }
        prev = han(c);
        normalized.push(c);
    }
    if let Some(&(value, weight)) = d.words.get(normalized.as_str())
        && weight == 5
    {
        return value.to_string();
    }
    let Some(tokens) = split(&normalized, d) else {
        return text.into();
    };
    let result = crate::zh_rules::compose(&tokens);
    if result.is_empty() || result.chars().any(han) {
        text.to_owned()
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_bundled_label_round_trips() {
        let mut seen = std::collections::HashSet::new();
        for row in include_str!("../models/zh-ui.tsv").lines() {
            let (label, english) = row.split_once('\t').unwrap();
            assert!(seen.insert(label) && !english.is_empty(), "{label}");
            assert_eq!(translate(label), english, "{label}");
        }
        assert!(seen.len() > 1000);
    }
    #[test]
    fn local_labels_preserve_numbers_and_untouched_content() {
        assert_eq!(translate("中文测试").to_lowercase(), "chinese test");
        assert_eq!(translate("Hello 4827"), "Hello 4827");
        assert_eq!(translate("123:45"), "123:45");
        assert!(translate("错误代码：A4827").contains("A4827"));
        assert!(translate("設定").to_lowercase().contains("setting"));
        assert_eq!(translate("确认"), translate("确 认"));
    }
    #[test]
    fn longer_messages_and_combinations() {
        let mut errors = vec![];
        for (line, expected) in [
            ("我今天在家工作", "I work today at home"),
            ("你明天有空吗？", "Are you free tomorrow?"),
            ("今天我不工作", "I do not work today"),
            ("她喜欢茶", "She likes tea"),
            ("请打开设置", "Please open settings"),
            ("我可以帮你吗", "Can I help you?"),
            ("他不喜欢咖啡", "He does not like coffee"),
            ("我喜欢喝咖啡", "I like to drink coffee"),
            ("你好，世界！", "Hello, world!"),
            (
                "请检查网络连接，然后重试。",
                "Check your network connection, then retry.",
            ),
            ("你好吗？", "How are you?"),
            (
                "登录失败，请稍后再试。",
                "Sign-in failed, please try again later.",
            ),
            ("错误代码：A4827", "Error code: A4827"),
            ("错误代码：AB-12.34", "Error code: AB-12.34"),
            ("明天见！", "See you tomorrow!"),
            ("早上好！", "Good morning!"),
        ] {
            let actual = translate(line);
            if actual != expected {
                errors.push(format!("{line}: {actual:?} expected {expected:?}"));
            }
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }
    #[test]
    fn dictionary_backed_words_beyond_the_interface() {
        assert!(data().words.len() > 100_000);
        assert!(translate("苹果").to_lowercase().contains("apple"));
        assert!(translate("图书馆").to_lowercase().contains("library"));
        assert!(translate("我喜欢咖啡").to_lowercase().contains("coffee"));
        assert_eq!(translate("我喜欢咖啡"), "I like coffee");
    }
}
