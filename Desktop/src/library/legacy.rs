// Read the Swift archive in place. Prefer a published transcript over the
// potentially incomplete live stream, including after a file re-transcription.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::collections::BTreeMap;
fn text(dir: &Path, name: &str) -> Result<String> {
    Ok(String::from_utf8(
        bytes(&dir.join(name))?.unwrap_or_default(),
    )?)
}
fn records(s: &str) -> impl Iterator<Item = Value> + '_ {
    s.lines().filter_map(|line| serde_json::from_str(line).ok())
}
fn field(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().trim().into()
}
fn seconds(stamp: &str) -> Option<f64> {
    let parts = stamp.split(':').collect::<Vec<_>>();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts
        .into_iter()
        .try_fold(0., |a, b| Some(a * 60. + b.parse::<u32>().ok()? as f64))
}
pub(super) fn lines(dir: &Path, meta: &Value) -> Result<Vec<Line>> {
    let published = text(dir, "transcript.md")?;
    let live = text(dir, "transcript-live.jsonl")?;
    let mut rows = vec![];
    for (index, s) in published.lines().enumerate() {
        let Some((stamp, rest)) = s.trim().strip_prefix('[').and_then(|s| s.split_once(']')) else {
            continue;
        };
        let Some(start) = seconds(stamp) else {
            continue;
        };
        let Some((speaker, content)) = rest.split_once(['：', ':']) else {
            continue;
        };
        let key = format!("{stamp}#{index}");
        let speaker = meta["speakerOverrides"][&key]
            .as_str()
            .unwrap_or(speaker)
            .trim();
        rows.push(Line {
            id: key,
            speaker: speaker.into(),
            text: content.trim().into(),
            start,
            end: start,
            words: Default::default(),
        });
    }
    let mut stream = vec![];
    for v in records(&live) {
        let Some(start) = v["t0"].as_f64() else {
            continue;
        };
        let content = field(&v, "text");
        if content.is_empty() {
            continue;
        }
        let mut speaker = field(&v, "speaker");
        if v["source"] == "me" || v["source"] == "microphone" {
            speaker = "我".into()
        }
        if speaker.is_empty() {
            speaker = "其他人".into()
        }
        let words: Vec<_> = v["words"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|w| {
                Some(TimedWord {
                    text: field(w, "text"),
                    start: w["t0"].as_f64()?,
                    end: w["t1"].as_f64()?,
                })
            })
            .collect();
        stream.push(Line {
            id: format!("live-{}", stream.len()),
            start,
            end: v["t1"].as_f64().unwrap_or(start + 3.).max(start),
            speaker,
            text: content,
            words: words.into(),
        });
    }
    if !rows.is_empty() {
        for i in 0..rows.len() {
            let start = rows[i].start;
            let fallback = (rows[i].text.chars().count() as f64 / 4.).clamp(1., 25.);
            rows[i].end = rows
                .get(i + 1)
                .map(|next| next.start)
                .filter(|t| *t > start)
                .unwrap_or(start + fallback)
                .min(start + fallback.max(8.));
        }
        // The published transcript may have been edited. Restore exact times
        // only when both the sentence and its coarse timestamp still match.
        let mut timing: HashMap<_, _> = stream
            .into_iter()
            .map(|l| ((l.start as u64, l.text.clone()), l))
            .collect();
        for line in &mut rows {
            if let Some(l) = timing.remove(&(line.start as u64, line.text.clone())) {
                line.start = l.start;
                line.end = l.end;
                line.words = l.words;
            }
        }
        return Ok(rows);
    }
    stream.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(stream)
}
pub(super) fn minutes(dir: &Path, n: &mut Note, full: bool) -> Result<()> {
    let mut md = if full {
        text(dir, "minutes-full.md")?
    } else {
        String::new()
    };
    if md.trim().is_empty() {
        md = text(dir, "minutes.md")?
    }
    n.points.clear();
    let mut section = String::new();
    for line in md.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if line.starts_with('#') {
            section = line.trim_start_matches('#').trim().into();
            continue;
        }
        if line.starts_with("<!--") || line == "---" {
            continue;
        }
        let s = line
            .trim_start_matches("> ")
            .trim_start_matches("- ")
            .trim_start_matches("* ")
            .replace("**", "");
        if s.is_empty() {
            continue;
        }
        n.points.push(Point {
            id: format!("md-{}", n.points.len()),
            section: section.clone(),
            text: s,
            ..Default::default()
        });
    }
    if full {
        let structured = bytes(&dir.join("minutes.json"))?
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .unwrap_or_default();
        if n.points.is_empty() {
            for (key, name) in [
                ("coreConclusions", "会议结论"),
                ("keyDiscussions", "讨论要点"),
                ("openQuestions", "待确认"),
            ] {
                for obj in structured[key].as_array().into_iter().flatten() {
                    let s = if key == "keyDiscussions" {
                        field(obj, "text")
                    } else {
                        field(obj, "content")
                    };
                    if !s.is_empty() {
                        n.points.push(Point {
                            id: id(),
                            section: name.into(),
                            text: s,
                            ..Default::default()
                        })
                    }
                }
            }
        }
        for item in structured["actionItems"].as_array().into_iter().flatten() {
            let content = field(item, "text");
            if content.is_empty() {
                continue;
            }
            n.tasks.push(Todo {
                id: item["id"].as_str().map(String::from).unwrap_or_else(id),
                text: content,
                done: item["done"] == true,
                owner: item["owner"].as_str().map(String::from),
                deadline: item["deadline"].as_str().map(String::from),
                provisional: false,
            })
        }
    }
    Ok(())
}
fn in_range(m: &Value, t: f64) -> bool {
    m["excludedRanges"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|v| {
            t >= v["start"].as_f64().unwrap_or_default()
                && t < v["end"].as_f64().unwrap_or(f64::INFINITY)
        })
}
pub(super) fn filter(n: &mut Note, dir: &Path, m: &Value) -> Result<()> {
    let hidden: Value = match bytes(&dir.join("insight-edits.json"))? {
        Some(b) => serde_json::from_slice(&b)?,
        None => Value::Null,
    };
    n.photos.retain(|p| {
        !in_range(m, p.time)
            && !hidden["hidden"]
                .as_array()
                .is_some_and(|a| a.contains(&json!((p.time * 1000.).round() as u64)))
    });
    n.lines.retain(|l| {
        !in_range(m, l.start)
            && !m["excludedSpeakers"].as_array().is_some_and(|a| {
                a.iter()
                    .any(|s| s == &l.speaker || n.names.get(&l.speaker).is_some_and(|v| s == v))
            })
    });
    if n.points
        .iter()
        .any(|p| p.id.starts_with("md-") && p.anchor.is_none())
    {
        let structured = bytes(&dir.join("minutes.json"))
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .unwrap_or_default();
        restore_anchors(n, &structured);
    }
    Ok(())
}

// Older Markdown kept the prose, while the corresponding JSON held the
// source times. Resolve only unambiguous matches against the visible transcript.
fn restore_anchors(n: &mut Note, data: &Value) {
    let discussions = data["keyDiscussions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let time = seconds(d["anchor"]["timecode"].as_str()?)?;
            let text = field(d, "text").replace("**", "");
            (!text.is_empty()).then(|| (text, field(&d["insight"], "section"), time))
        })
        .collect::<Vec<_>>();
    let mut seen_ranges = HashSet::new();
    for p in n.points.iter_mut().filter(|p| p.id.starts_with("md-")) {
        let first_in_range = p.section.contains('–') && seen_ranges.insert(p.section.as_str());
        if p.anchor.is_some() {
            continue;
        }

        let mut matches = discussions.iter().filter(|(text, title, _)| {
            (title.is_empty() || *title == p.section)
                && (p.text == *text
                    || p.text
                        .strip_prefix(text)
                        .is_some_and(|r| r.starts_with(" · ")))
        });
        let time = match (matches.next(), matches.next()) {
            (Some((_, _, time)), None) => Some(*time),
            (None, None) if first_in_range => p
                .section
                .split_once('–')
                .and_then(|(a, _)| seconds(a.trim())),
            _ => None,
        };
        if let Some(t) = time {
            p.anchor = n
                .lines
                .iter()
                .filter(|l| (l.start - t).abs() <= 2. || (l.start <= t && t <= l.end))
                .min_by(|a, b| (a.start - t).abs().total_cmp(&(b.start - t).abs()))
                .map(|l| l.id.clone());
        }
    }
}
pub(super) fn read(dir: &Path, meta: &Value) -> Result<Note> {
    let names: BTreeMap<String, String> = bytes(&dir.join("live-speaker-names.json"))?
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default();
    let mut n = Note {
        version: 1,
        lines: lines(dir, meta)?,
        names,
        ..Default::default()
    };
    let slides = dir.join("slides");
    if slides.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        for entry in fs::read_dir(slides)?.flatten() {
            let path = entry.path();
            if !regular(&path) || path.extension() != Some("jpg".as_ref()) {
                continue;
            }
            let Some(ms) = path
                .file_stem()
                .and_then(|s| s.to_str()?.parse::<u32>().ok())
                .filter(|t| *t < 864000000)
            else {
                continue;
            };
            n.photos.push(Photo {
                id: format!("slide-{ms}"),
                time: ms as f64 / 1000.,
                jpeg: STANDARD.encode(fs::read(path)?).into(),
            })
        }
        n.photos.sort_by(|a, b| a.time.total_cmp(&b.time));
    }
    minutes(dir, &mut n, true)?;
    for item in records(&text(dir, "qa.jsonl")?) {
        if item["kind"] == "reset" {
            n.chat.clear();
            continue;
        }
        let (q, a) = (field(&item, "question"), field(&item, "answer"));
        if !q.is_empty() && !a.is_empty() {
            n.chat.extend([q, a])
        }
    }
    Ok(n)
}
#[test]
fn restore_markdown_discussion_times_only_when_unambiguous() {
    let mut n = Note::new("旧会议", "");
    n.lines.push(Line {
        id: "line".into(),
        start: 77.,
        end: 81.,
        speaker: "A".into(),
        text: "核对名单".into(),
        words: Default::default(),
    });
    n.points.push(Point {
        id: "md-0".into(),
        section: "报名".into(),
        text: "周四核对 · 负责".into(),
        ..Default::default()
    });
    let record = json!({"text":"**周四**核对","anchor":{"timecode":"00:01:17"},"insight":{"section":"报名"}});
    restore_anchors(&mut n, &json!({"keyDiscussions":[record,record]}));
    assert!(n.points[0].anchor.is_none());
    restore_anchors(&mut n, &json!({"keyDiscussions":[record]}));
    assert_eq!(n.points[0].anchor.as_deref(), Some("line"));
    n.lines.clear();
    n.points[0].anchor = None;
    restore_anchors(&mut n, &json!({"keyDiscussions":[record]}));
    assert!(n.points[0].anchor.is_none());
}
