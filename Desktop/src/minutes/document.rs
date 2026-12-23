//! A reading order for both incremental summaries and the finished meeting.
//! References never change the stored notes or the model's illustration choices.
use crate::model::*;
use std::collections::{HashMap, HashSet};
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub enum Kind {
    Overview,
    Topic,
    Pending,
    Appendix,
}
pub struct Paragraph<'a> {
    pub point: &'a Point,
    pub source: Option<&'a Line>,
    pub image: Option<usize>,
}
pub struct Chapter<'a> {
    pub title: &'a str,
    pub kind: Kind,
    pub paragraphs: Vec<Paragraph<'a>>,
}
pub struct Document<'a> {
    pub chapters: Vec<Chapter<'a>>,
    pub remaining: Vec<usize>,
}

fn heading(p: &Point) -> (Kind, &str) {
    if p.id.starts_with("md-") {
        if let Some((range, title)) = p.section.split_once(" · ") {
            if range.split_once('–').is_some_and(|(a, b)| {
                super::illustrations::time(a).is_some() && super::illustrations::time(b).is_some()
            }) && !title.trim().is_empty()
            {
                return (Kind::Topic, title.trim());
            }
        }
    }
    match p.section.trim() {
        "核心结论" | "会议概览" | "会议结论" | "会议摘要" => {
            (Kind::Overview, "会议概览")
        }
        "未决" | "待确认" | "未决问题" => (Kind::Pending, "待确认"),
        s @ ("会中速记" | "章节视图" | "原始记录") => (Kind::Appendix, s),
        "" | "讨论要点" => (
            Kind::Topic,
            p.tags
                .first()
                .map(String::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("讨论要点"),
        ),
        s => (Kind::Topic, s),
    }
}
pub fn outline<'a>(
    points: &'a [Point],
    lines: &'a [Line],
    photos: &[Photo],
    tasks: &[Todo],
) -> Document<'a> {
    let sources: HashMap<_, _> = lines.iter().map(|l| (l.id.as_str(), l)).collect();
    let images: HashMap<_, _> = photos
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i))
        .collect();
    let explicit = |p: &Point| p.photo.as_deref().and_then(|k| images.get(k).copied());
    let mut used: HashSet<_> = points.iter().filter_map(explicit).collect();
    let mut chapters: Vec<Chapter> = Vec::new();
    let mut index = HashMap::new();
    for point in points {
        // Older exports repeated every checklist item as a plain bullet.
        if point.id.starts_with("md-")
            && point.section == "待办"
            && point.photo.is_none()
            && tasks.iter().any(|t| point.text.trim() == t.text.trim())
        {
            continue;
        }
        let (kind, title) = heading(point);
        let source = point
            .anchor
            .as_deref()
            .and_then(|id| sources.get(id).copied());
        // Legacy paragraphs had no image IDs. Show only the screen that was
        // actually visible at this time, never an earlier, already replaced slide.
        let mut image = explicit(point);
        if point.id.starts_with("md-") && point.photo.is_none() && kind == Kind::Topic {
            if let Some(line) = source {
                image = photos
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| (0.0..=90.0).contains(&(line.start - p.time)))
                    .max_by(|a, b| a.1.time.total_cmp(&b.1.time))
                    .map(|(i, _)| i)
                    .filter(|i| used.insert(*i));
            }
        }
        let i = *index.entry((kind, title)).or_insert_with(|| {
            chapters.push(Chapter {
                title,
                kind,
                paragraphs: vec![],
            });
            chapters.len() - 1
        });
        chapters[i].paragraphs.push(Paragraph {
            point,
            source,
            image,
        });
    }
    chapters.sort_by_key(|c| c.kind);
    Document {
        chapters,
        remaining: (0..photos.len()).filter(|i| !used.contains(i)).collect(),
    }
}

pub fn markdown(n: &Note) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    for chapter in outline(&n.points, &n.lines, &n.photos, &n.tasks).chapters {
        let _ = writeln!(text, "\n## {}\n", chapter.title);
        for p in chapter.paragraphs {
            let _ = writeln!(text, "- {}", p.point.text);
            if let Some(i) = p.image {
                let _ = writeln!(
                    text,
                    "  > {} · {}",
                    stamp(n.photos[i].time),
                    p.point.caption.as_deref().unwrap_or("会议画面")
                );
            }
            if let Some(detail) = &p.point.after {
                let _ = writeln!(text, "  {detail}");
            }
        }
    }
    if !n.tasks.is_empty() {
        text.push_str("\n## 行动项\n\n");
        for t in &n.tasks {
            let _ = write!(text, "- [{}] {}", if t.done { "x" } else { " " }, t.text);
            for v in [&t.owner, &t.deadline].into_iter().flatten() {
                let _ = write!(text, " · {v}");
            }
            text.push('\n');
        }
    }
    text
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::minutes::apply;
    use serde_json::json;

    fn sample() -> Note {
        let mut n = Note::new("研讨会", "");
        n.lines.push(Line {
            id: "utterance".into(),
            start: 77.3,
            end: 82.,
            speaker: "A".into(),
            text: "两组数据保持相同口径".into(),
            words: Default::default(),
        });
        for t in [12, 74, 81] {
            n.photos.push(Photo {
                id: t.to_string(),
                time: t as f64,
                jpeg: "data".into(),
            });
        }
        n
    }

    #[test]
    fn structured_meeting_keeps_the_explanation_and_figure_on_revision() {
        let mut n = sample();
        let data = json!({
            "coreConclusions":[{"text":"继续对照试验"}],
            "blocks":[{"title":" 试用数据 ","bullets":[{"text":"统计口径一致","anchor":"01:17","slide":"1:14","caption":"样本分布","after":"剔除重复记录。"}]},
                      {"title":"试用方式","bullets":[{"text":"分批开放","slide":"01:14"}]}],
            "actionItems":[{"text":"同步名单","owner":"林夏","deadline":"周四"}],
            "openQuestions":[{"text":"何时开放？"}]
        });
        apply(&mut n, &data, &HashSet::from(["74".into()]), false).unwrap();
        assert_eq!(n.points[1].anchor.as_deref(), Some("utterance"));
        assert_eq!(n.points[1].photo.as_deref(), Some("74"));
        assert!(n.points[2].photo.is_none());
        let text = markdown(&n);
        assert!(text
            .contains("## 试用数据\n\n- 统计口径一致\n  > 00:01:14 · 样本分布\n  剔除重复记录。"));
        assert!(text.contains("- [ ] 同步名单 · 林夏 · 周四"));
        let update = json!({"blocks":[{"title":"试用数据","bullets":[{"text":"排除重复样本","id":n.points[1].id},{"text":"新样本","anchor":{"timecode":"00:01:17"}}]}]});
        apply(&mut n, &update, &HashSet::new(), true).unwrap();
        let doc = outline(&n.points, &n.lines, &n.photos, &n.tasks);
        assert_eq!(
            doc.chapters.iter().map(|c| c.title).collect::<Vec<_>>(),
            ["会议概览", "试用数据", "试用方式", "待确认"]
        );
        let paras = &doc.chapters[1].paragraphs;
        assert_eq!(paras.len(), 2);
        assert!(paras.iter().all(|p| p.source.is_some()));
        assert_eq!(paras[0].image, Some(1));
        assert_eq!(paras[0].point.caption.as_deref(), Some("样本分布"));
        assert_eq!(doc.remaining, [0, 2]);
    }

    #[test]
    fn checklist_only_replaces_matching_legacy_rows() {
        let mut n = sample();
        n.tasks.push(Todo {
            id: id(),
            text: "发邀请".into(),
            done: false,
            owner: None,
            deadline: None,
            provisional: false,
        });
        for (i, txt) in ["发邀请", "发邀请前检查名单"].iter().enumerate() {
            n.points.push(Point {
                id: format!("md-{i}"),
                text: (*txt).into(),
                section: "待办".into(),
                ..Default::default()
            });
        }
        let output = markdown(&n);
        assert!(output.contains("- 发邀请前检查名单"));
        assert!(output.contains("- [ ] 发邀请"));
        assert!(!output.contains("- 发邀请\n"));
    }

    #[test]
    fn legacy_illustrations_never_take_future_stale_or_reserved_frames() {
        let mut n = sample();
        for i in 0..2 {
            n.points.push(Point {
                id: format!("md-{i}"),
                anchor: Some("utterance".into()),
                ..Default::default()
            });
        }
        let doc = outline(&n.points, &n.lines, &n.photos, &n.tasks);
        let paras = &doc.chapters[0].paragraphs;
        assert_eq!(paras[0].image, Some(1));
        assert_eq!(paras[1].image, None);
        assert_eq!(doc.remaining, [0, 2]);
        assert!(n.points[0].photo.is_none());
        n.points[1].photo = Some("74".into());
        assert_eq!(
            outline(&n.points, &n.lines, &n.photos, &n.tasks).chapters[0].paragraphs[0].image,
            None
        );
        n.lines[0].start = 200.;
        assert_eq!(
            outline(&n.points, &n.lines, &n.photos, &n.tasks).remaining,
            [0, 2]
        );
        n.lines.clear();
        assert_eq!(
            outline(&n.points, &n.lines, &n.photos, &n.tasks).remaining,
            [0, 2]
        );
    }
}
