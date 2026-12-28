//! Small, local grammar rules for OCR labels and short Chinese sentences.
type Token = (String, String);

fn punctuation(s: &str) -> Option<&'static str> {
    Some(match s {
        "。" | "." => ".",
        "？" | "?" => "?",
        "！" | "!" => "!",
        "，" | "," | "、" => ",",
        "：" | ":" => ":",
        "；" | ";" => ";",
        "（" | "(" => "(",
        "）" | ")" => ")",
        "【" | "[" => "[",
        "】" | "]" => "]",
        "％" | "%" => "%",
        "—" => "—",
        _ => return None,
    })
}

fn append(out: &mut String, word: &str) {
    let word = word.trim();
    if word.is_empty() {
        return;
    }
    let adjacent_digits = word.starts_with(|c: char| c.is_ascii_digit())
        && out.ends_with(|c: char| c.is_ascii_digit());
    if !out.is_empty()
        && !out.ends_with([' ', '(', '[', '/', '-', '$', '#', '@'])
        && !word.starts_with(['.', ',', '?', '!', ':', ';', ')', ']', '%', '/', '-', '’'])
        && !adjacent_digits
    {
        out.push(' ');
    }
    out.push_str(word);
}

fn pronoun(zh: &str, possessive: bool) -> Option<&'static str> {
    let forms = match zh {
        "我" => ("I", "my"),
        "你" | "您" | "你们" | "你們" => ("you", "your"),
        "他" => ("he", "his"),
        "她" => ("she", "her"),
        "它" => ("it", "its"),
        "我们" | "我們" => ("we", "our"),
        "他们" | "他們" | "她们" | "她們" | "它们" | "它們" => ("they", "their"),
        _ => return None,
    };
    Some(if possessive { forms.1 } else { forms.0 })
}

// UI button labels are title-cased in isolation, but "Please Open Settings"
// is not how English instructions read. Keep product names, codes and acronyms.
fn in_sentence(source: &str, word: &str) -> String {
    let mut value = word.to_owned();
    if source != word
        && !matches!(
            source,
            "微信" | "中文" | "英语" | "英文" | "中国" | "美国" | "日本"
        )
        && !["I ", "I'", "I’"].iter().any(|s| word.starts_with(*s))
        && word.as_bytes().get(1).is_some_and(u8::is_ascii_lowercase)
        && !word.chars().skip(1).any(char::is_uppercase)
    {
        value[..1].make_ascii_lowercase();
    }
    value
}

fn time_word(key: &str) -> bool {
    matches!(
        key,
        "今天"
            | "明天"
            | "昨天"
            | "现在"
            | "現在"
            | "今晚"
            | "稍后"
            | "稍後"
            | "每天"
            | "明天早上"
            | "明天下午"
            | "明天晚上"
            | "今天早上"
            | "今天下午"
            | "今天晚上"
            | "明早"
            | "下周"
            | "周末"
    )
}

fn clause(tokens: &[Token]) -> String {
    let mut out = String::new();
    let mut tail = String::new();
    let zh = |i: usize| tokens.get(i).map_or("", |t| t.0.as_str());
    let start = usize::from(time_word(zh(0)) && pronoun(zh(1), false).is_some());
    let be = match zh(start) {
        "我" => "am",
        "你" | "您" | "你们" | "你們" | "我们" | "我們" | "他们" | "他們" | "她们" | "她們" => {
            "are"
        }
        _ => "is",
    };
    let auxiliary = if be == "is" { "does" } else { "do" };
    let question = tokens
        .last()
        .is_some_and(|t| matches!(t.0.as_str(), "吗" | "嗎"));
    let mut i = start;
    if start > 0 {
        append(&mut tail, &in_sentence(zh(0), &tokens[0].1));
    }
    // Invert only an explicit subject. A bare label may also end in a question.
    if question
        && let Some(subject) = pronoun(zh(start), false)
        && zh(start + 1) != "的"
    {
        i += 1;
        if time_word(zh(i)) {
            append(&mut tail, &in_sentence(zh(i), &tokens[i].1));
            i += 1;
        }
        let first = match zh(i) {
            "是" | "在" | "很" | "有空" | "好" | "忙" | "累" | "饿" | "开心" | "高兴" => {
                be
            }
            "能" | "可以" | "会" | "會" | "能够" => "can",
            "应该" => "should",
            _ => auxiliary,
        };
        append(&mut out, first);
        append(&mut out, subject);
        if matches!(
            zh(i),
            "是" | "很" | "能" | "可以" | "会" | "會" | "能够" | "应该"
        ) {
            i += 1;
        }
    }
    while i < tokens.len() {
        let (source, gloss) = &tokens[i];
        let key = source.as_str();
        let next = zh(i + 1);
        let previous = if i > 0 { zh(i - 1) } else { "" };
        let subject_before = pronoun(previous, false).is_some()
            || (time_word(previous) && i >= 2 && pronoun(zh(i - 2), false).is_some());
        let third = be == "is" && subject_before && !question;
        let embedded = in_sentence(key, gloss);
        let word = match key {
            "吗" | "嗎" | "呢" | "了" | "吧" | "啊" | "呀" | "着" if tokens.len() > 1 => "",
            "一" if matches!(
                next,
                "个" | "個" | "条" | "條" | "张" | "張" | "件" | "位" | "本" | "只"
            ) =>
            {
                if tokens
                    .get(i + 2)
                    .is_some_and(|t| t.1.starts_with(['a', 'e', 'i', 'o', 'u']))
                {
                    "an"
                } else {
                    "a"
                }
            }
            "个" | "個" | "条" | "條" | "张" | "張" | "件" | "位" | "本" | "只"
                if previous.ends_with(|c: char| {
                    c.is_ascii_digit() || "一二两兩三四五六七八九十几幾".contains(c)
                }) =>
            {
                ""
            }
            "的" if !out.is_empty() => "’s",
            "是" => be,
            "不是" => {
                append(&mut out, be);
                "not"
            }
            "不" if next == "是" => {
                i += 1;
                append(&mut out, be);
                "not"
            }
            "不" if matches!(next, "能" | "可以" | "会" | "會") => {
                i += 1;
                "cannot"
            }
            "不会" | "不可以" | "不能" | "不能够" => "cannot",
            "能" | "可以" | "能够" if !next.is_empty() => "can",
            "不想" if third => "does not want to",
            "不需要" if third => "does not need",
            "不" if matches!(next, "忙" | "累" | "高兴" | "开心" | "饿" | "冷" | "热")
                && subject_before =>
            {
                append(&mut out, be);
                "not"
            }
            "没" | "沒" if next == "有" => {
                i += 1;
                if out.is_empty() {
                    "no"
                } else {
                    append(&mut out, auxiliary);
                    "not have"
                }
            }
            "没" | "沒" if next != "有" => "did not",
            "没有" | "沒有" if i == 0 => "no",
            "没有" | "沒有" => {
                append(&mut out, auxiliary);
                "not have"
            }
            "不" if !question && subject_before => {
                append(&mut out, auxiliary);
                "not"
            }
            "不" => "not",
            "很" if subject_before => be,
            "喜欢" if third => "likes",
            "爱" if third => "loves",
            "需要" if third => "needs",
            "想要" if third => "wants",
            "想要"
                if matches!(
                    next,
                    "喝" | "喝水" | "吃" | "买" | "看" | "去" | "来" | "学习" | "工作"
                ) =>
            {
                "want to"
            }
            "喜欢"
                if matches!(
                    next,
                    "喝" | "喝水"
                        | "吃"
                        | "买"
                        | "看"
                        | "去"
                        | "来"
                        | "学习"
                        | "工作"
                        | "喝咖啡"
                        | "玩游戏"
                        | "看电影"
                ) =>
            {
                "like to"
            }
            "想" if !next.is_empty() => {
                if !question && matches!(previous, "他" | "她" | "它") {
                    "wants to"
                } else {
                    "want to"
                }
            }
            "有" if i > 0 && be == "is" && !question => "has",
            "有" => "have",
            "请" | "請" => "please",
            _ if time_word(key) && !next.is_empty() && next != "是" && !gloss.is_empty() => {
                append(&mut tail, &embedded);
                ""
            }
            "在" if !next.is_empty() => {
                let place = tokens[i + 1].1.as_str();
                let preposition = match next {
                    "哪里" | "哪裡" | "哪儿" | "哪兒" => {
                        out = format!("where {be} {out}");
                        i += 2;
                        continue;
                    }
                    "这里" | "這裡" | "那里" | "那裡" => "",
                    "家" | "学校" | "學校" | "公司" | "办公室" | "辦公室" => "at",
                    _ => "in",
                };
                let last = matches!(zh(i + 2), "" | "吗" | "嗎" | "呢" | "了");
                if last && !question && !out.is_empty() {
                    append(&mut out, be);
                }
                let dst = if last { &mut out } else { &mut tail };
                append(dst, preposition);
                append(dst, place);
                i += 1;
                ""
            }
            _ if next == "的" && pronoun(key, true).is_some() => {
                i += 1;
                pronoun(key, true).unwrap()
            }
            _ if i == start => pronoun(key, false).unwrap_or(&embedded),
            "我" => "me",
            "他" => "him",
            "她" => "her",
            "我们" | "我們" => "us",
            "他们" | "他們" => "them",
            _ => embedded.as_str(),
        };
        append(&mut out, word);
        i += 1;
    }
    append(&mut out, &tail);
    if question && !out.ends_with('?') {
        out.push('?');
    }
    out
}

pub fn compose(tokens: &[(String, String)]) -> String {
    let mut out = String::new();
    let mut start = 0;
    for i in 0..=tokens.len() {
        let mark = tokens.get(i).and_then(|t| punctuation(&t.0));
        if i < tokens.len() && mark.is_none() {
            continue;
        }
        let mut part = clause(&tokens[start..i]);
        let digits = part.starts_with(|c: char| c.is_ascii_digit())
            && out.ends_with(['.', ',', ':'])
            && out.chars().rev().nth(1).is_some_and(|c| c.is_ascii_digit());
        if digits {
            out.push_str(&part);
        } else {
            if (out.is_empty() || out.ends_with(['.', '?', '!']))
                && tokens.get(start).is_some_and(|t| t.0 != t.1)
                && let Some(initial) = part.get_mut(..1)
            {
                initial.make_ascii_uppercase();
            }
            append(&mut out, &part);
        }
        if let Some(mark) = mark
            && !(matches!(mark, "?" | "!") && out.ends_with(mark))
        {
            append(&mut out, mark);
        }
        start = i + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(pairs: &[(&str, &str)]) -> String {
        compose(
            &pairs
                .iter()
                .map(|&(z, e)| (z.into(), e.into()))
                .collect::<Vec<_>>(),
        )
    }
    #[test]
    fn questions_and_possession() {
        assert_eq!(
            line(&[
                ("你", "you"),
                ("有", "have"),
                ("时间", "time"),
                ("吗", ""),
                ("？", "?")
            ]),
            "Do you have time?"
        );
        assert_eq!(
            line(&[
                ("我", "I"),
                ("的", ""),
                ("账号", "account"),
                ("：", ":"),
                ("aB-729", "aB-729")
            ]),
            "My account: aB-729"
        );
    }
    #[test]
    fn time_location_and_negation() {
        assert_eq!(
            line(&[
                ("我", "I"),
                ("今天", "today"),
                ("在", "in"),
                ("家", "home"),
                ("工作", "work")
            ]),
            "I work today at home"
        );
        assert_eq!(
            line(&[
                ("我", "I"),
                ("不", "not"),
                ("喜欢", "like"),
                ("咖啡", "coffee")
            ]),
            "I do not like coffee"
        );
    }
    #[test]
    fn numbers_and_punctuation() {
        assert_eq!(
            line(&[
                ("进度", "progress"),
                ("：", ":"),
                ("9", "9"),
                ("5", "5"),
                ("％", "%")
            ]),
            "Progress: 95%"
        );
        assert_eq!(line(&[("12", "12"), (":", ":"), ("30", "30")]), "12:30");
    }
    #[test]
    fn time_and_questions() {
        assert_eq!(
            line(&[
                ("你", "you"),
                ("明天", "Tomorrow"),
                ("有空", "free"),
                ("吗", "?")
            ]),
            "Are you free tomorrow?"
        );
        assert_eq!(
            line(&[
                ("今天", "Today"),
                ("我", "I"),
                ("不", "not"),
                ("工作", "work")
            ]),
            "I do not work today"
        );
        assert_eq!(
            line(&[
                ("我", "I"),
                ("可以", "Sure"),
                ("帮", "help"),
                ("你", "you"),
                ("吗", "?")
            ]),
            "Can I help you?"
        );
    }
    #[test]
    fn instructions_and_short_sentences() {
        assert_eq!(
            line(&[("请", "please"), ("打开", "Open"), ("设置", "Settings")]),
            "Please open settings"
        );
        assert_eq!(
            line(&[("请", "please"), ("打开", "Open"), ("微信", "WeChat")]),
            "Please open WeChat"
        );
        assert_eq!(
            line(&[("她", "she"), ("喜欢", "like"), ("茶", "tea")]),
            "She likes tea"
        );
        assert_eq!(
            line(&[
                ("他", "he"),
                ("不", "not"),
                ("喜欢", "like"),
                ("咖啡", "coffee")
            ]),
            "He does not like coffee"
        );
    }
}
