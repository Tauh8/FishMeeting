// Match AssistantRetrieval's time scopes and budgets. Rank Chinese bigrams without
// putting the meeting in a persistent search index.
use crate::model::*;
use regex::Regex;
use std::{
    collections::{BTreeSet, HashSet},
    sync::LazyLock,
};
static WINDOW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:最近|过去|刚才|近)\s*([0-9]{1,3})\s*(分钟|秒)").unwrap());
static TS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([0-9]+):([0-5][0-9]):([0-5][0-9])\]").unwrap());

fn terms(text: &str) -> HashSet<String> {
    let mut terms = HashSet::new();
    for w in text
        .chars()
        .take(180)
        .collect::<String>()
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if w.is_ascii() {
            terms.insert(w.to_string());
        } else {
            terms.extend(
                w.chars()
                    .zip(w.chars().skip(1))
                    .map(|(a, b)| format!("{a}{b}")),
            );
        }
    }
    terms
}
pub fn select(n: &Note, q: &str, mention: bool, elapsed: f64) -> String {
    let rows = &n.lines;
    let Some(last) = rows.last() else {
        return String::new();
    };
    let end = if n.active {
        last.end.max(elapsed)
    } else {
        last.end
    };
    let (quote, query) = q
        .strip_prefix("> ")
        .and_then(|s| s.split_once("\n\n"))
        .unwrap_or(("", q));
    let focus = TS.captures(quote).map(|m| {
        [3600., 60., 1.]
            .iter()
            .enumerate()
            .map(|(i, w)| m[i + 1].parse::<f64>().unwrap_or(0.) * w)
            .sum::<f64>()
    });
    let deep = [
        "整场", "总结", "对比", "风险", "矛盾", "所有", "决策", "梳理", "待办",
    ]
    .iter()
    .any(|k| query.contains(k));
    let mut budget = if deep { 30000 } else { 9000 };
    let named = |r: &Line| {
        let label = n.speaker(&r.speaker);
        label.chars().count() > 1 && query.contains(label)
    };
    let recent = ["刚才", "刚刚", "现在", "正在"]
        .iter()
        .any(|k| query.contains(k));
    let seconds = if mention {
        Some(90.)
    } else if focus.is_some() {
        None
    } else if let Some(c) = WINDOW.captures(query) {
        Some(c[1].parse::<f64>().ok().unwrap_or(0.) * if &c[2] == "秒" { 1. } else { 60. })
    } else if recent && !deep && !rows.iter().any(named) {
        Some(120.)
    } else {
        None
    };
    let mut chosen = BTreeSet::new();
    let total = budget;
    let mut take = |i: usize, remaining: &mut usize| {
        if let Some(r) = rows.get(i) {
            if *remaining > 0 && chosen.insert(i) {
                *remaining = remaining.saturating_sub(
                    r.text.chars().count() + n.speaker(&r.speaker).chars().count() + 16,
                )
            }
        }
    };
    if let Some(t) = seconds {
        for (i, l) in rows
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, r)| r.end >= end - t)
        {
            if l.start <= end {
                take(i, &mut budget)
            }
        }
    } else {
        if let Some(center) = focus {
            let mut nearby = rows
                .iter()
                .enumerate()
                .filter(|(_, r)| (r.start - center).abs() < 65.)
                .collect::<Vec<_>>();
            nearby.sort_by_key(|(_, r)| ((r.start - center).abs() * 1000.) as u64);
            for (i, _) in nearby {
                take(i, &mut budget);
            }
        }
        for i in (0..rows.len()).rev().take(4) {
            take(i, &mut budget)
        }
        for (i, _) in rows.iter().enumerate().rev().filter(|(_, r)| named(r)) {
            if budget <= total / 2 {
                break;
            }
            take(i, &mut budget)
        }
        let terms = terms(query);
        let mut ranked = rows
            .iter()
            .enumerate()
            .filter_map(|(i, l)| {
                let text = l.text.to_lowercase();
                let hits = terms.iter().filter(|k| text.contains(*k)).count();
                (hits > 0).then_some((hits, i))
            })
            .collect::<Vec<_>>();
        ranked.sort_unstable();
        for (_, i) in ranked.into_iter().rev().take(100) {
            if budget <= total / 4 {
                break;
            }
            take(i, &mut budget);
            take(i.wrapping_sub(1), &mut budget);
            take(i + 1, &mut budget);
        }
        if deep {
            for i in (0..rows.len()).step_by((rows.len() / 150).max(1)) {
                take(i, &mut budget)
            }
        }
        for i in (0..rows.len()).rev() {
            if budget == 0 {
                break;
            }
            take(i, &mut budget)
        }
    }
    chosen
        .into_iter()
        .map(|i| {
            let l = &rows[i];
            format!(
                "[{}] {}：{}\n",
                stamp(l.start),
                n.speaker(&l.speaker),
                l.text
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn time_range_and_early_evidence() {
        let mut note = Note::new("", "");
        for i in 0..2000 {
            note.lines.push(Line {
                words: Default::default(),
                id: id(),
                start: i as f64,
                end: i as f64 + 1.,
                speaker: "说话人 1".into(),
                text: if i == 12 {
                    "合同延期".into()
                } else {
                    "工作报告".repeat(10)
                },
            });
        }
        assert!(select(&note, "合同延期原因", false, 0.).contains("合同延期"));
        assert!(!select(&note, "刚才5分钟合同延期了吗", false, 0.).contains("合同延期"));
        assert!(
            select(&note, "> 说话人 [00:00:12] 这一段\n\n结论呢", false, 0.).contains("合同延期")
        );
        assert!(!select(&note, "合同延期", true, 0.).contains("合同延期"));
    }
}
