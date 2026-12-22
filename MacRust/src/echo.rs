// Port of EchoDeduplicator.swift for disposable model inputs. Never mutate the
// recorded transcript: timestamps and original wording stay available for playback.
use crate::model::Line;
use std::collections::HashSet;

fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn fragments(text: &str) -> Vec<&str> {
    const PUNCTUATION: &str = "。！？!?；;，,.";
    let mut start = 0;
    let mut split = Vec::new();
    let mut question = false;
    for (i, c) in text.char_indices() {
        let next = i + c.len_utf8();
        let rest = &text[next..];
        let connects =
            |terms: &[&str]| terms.iter().any(|term| rest.trim_start().starts_with(term));
        let boundary = if PUNCTUATION.contains(c) {
            question |= matches!(c, '?' | '？');
            if rest.starts_with(|v: char| PUNCTUATION.contains(v)) {
                continue;
            }
            let separate = !question || !connects(&["还是", "或者", "或是"]);
            question = false;
            separate
        } else {
            "嘛吗呢吧啊呀哦".contains(c) && connects(&["所以", "然后", "但是", "不过", "而且"])
        };
        if boundary {
            split.push(&text[start..next]);
            start = next;
        }
    }
    if start < text.len() {
        split.push(&text[start..]);
    }
    split
}

fn trim_echo(text: &str, reference: &str) -> Option<String> {
    let full = normalize(text);
    if full.chars().count() < 4 || reference.chars().count() < 4 {
        return Some(text.into());
    }
    if reference.contains(&full) {
        return None;
    }
    let reference: Vec<_> = reference.chars().collect();
    let grams = reference.windows(3).collect::<HashSet<_>>();
    let mut kept = String::new();
    for fragment in fragments(text) {
        let words = normalize(fragment).chars().collect::<Vec<_>>();
        if words.len() >= 4 && reference.windows(words.len()).any(|w| w == words) {
            continue;
        }
        if words.len() >= 6 {
            let hits = words.windows(3).filter(|w| grams.contains(w)).count();
            if hits * 100 >= 62 * (words.len() - 2) {
                continue;
            }
        }
        kept.push_str(fragment);
    }
    (!normalize(&kept).is_empty()).then_some(kept)
}

pub fn filter(lines: &mut Vec<Line>) {
    if !lines.iter().any(|l| l.speaker == "我") {
        return;
    }
    let mut system = lines
        .iter()
        .filter(|l| l.speaker != "我")
        .map(|l| (l.start, l.end, normalize(&l.text)))
        .collect::<Vec<_>>();
    if system.is_empty() {
        return;
    }
    system.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut high = 0.0_f64;
    let ends = system
        .iter()
        .map(|s| {
            high = high.max(s.1);
            high
        })
        .collect::<Vec<_>>();
    lines.retain_mut(|l| {
        if l.speaker != "我" {
            return true;
        }
        let lo = ends.partition_point(|end| *end < l.start - 5.);
        let hi = system.partition_point(|s| s.0 <= l.end + 5.);
        if lo >= hi {
            return true;
        }
        let reference = system[lo..hi]
            .iter()
            .filter(|s| s.1 >= l.start - 5.)
            .map(|s| s.2.as_str())
            .collect::<String>();
        if let Some(text) = trim_echo(&l.text, &reference) {
            l.text = text;
            true
        } else {
            false
        }
    });
}
