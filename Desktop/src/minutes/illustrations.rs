// The model addresses paragraphs and local slide times, never files. Keep the
// post-meeting and in-meeting representations interchangeable.
use super::*;

pub(super) fn time(value: &str) -> Option<String> {
    let mut parts = value.trim().rsplit(':').map(|p| {
        if p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse::<u32>().ok()
    });
    let s = parts.next()??;
    let m = parts.next()??;
    let h = parts.next().unwrap_or(Some(0))?;
    (s < 60 && m < 60 && parts.next().is_none()).then(|| format!("{h:02}:{m:02}:{s:02}"))
}

pub(super) fn rows(data: &Value) -> Vec<(String, &str, &Value)> {
    let mut out = Vec::new();
    for (name, prefix, title) in [
        ("coreConclusions", "C", "会议概览"),
        ("points", "P", ""),
        ("keyDiscussions", "D", "讨论要点"),
    ] {
        for (i, row) in data[name].as_array().into_iter().flatten().enumerate() {
            let section = if prefix == "C" {
                title
            } else {
                row["section"]
                    .as_str()
                    .or_else(|| row["insight"]["section"].as_str())
                    .filter(|x| !x.trim().is_empty())
                    .unwrap_or(title)
            };
            out.push((format!("{prefix}{}", i + 1), section, row));
        }
    }
    for (i, block) in data["blocks"].as_array().into_iter().flatten().enumerate() {
        for (j, row) in block["bullets"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            out.push((
                format!("B{}.{}", i + 1, j + 1),
                block["title"].as_str().unwrap_or("讨论要点"),
                row,
            ));
        }
    }
    for (i, row) in data["openQuestions"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        out.push((format!("Q{}", i + 1), "待确认", row));
    }
    out
}

pub(super) fn chosen<'a>(
    data: &'a Value,
    target: &str,
    row: &'a Value,
    allowed: impl Fn(&str) -> bool,
) -> Option<(&'a Value, String)> {
    data["illustrations"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .filter(|item| item["target"] == target)
        .chain([&row["insight"], row])
        .find_map(|item| {
            let t = time(item["slide"].as_str()?)?;
            allowed(&t).then_some((item, t))
        })
}

pub(super) fn layout(
    raw: String,
    photos: &[Photo],
    retry: impl FnOnce(&str) -> Result<String>,
) -> String {
    if photos.is_empty() {
        return raw;
    }
    let Ok(mut data) = parse(&raw) else {
        return raw;
    };
    if data.get("illustrations").is_some() {
        return raw;
    }
    let available = photos.iter().map(|p| stamp(p.time)).collect::<HashSet<_>>();
    let mut outline = String::new();
    for (key, _, row) in rows(&data) {
        let Some(text) = row["text"].as_str().or_else(|| row.as_str()) else {
            continue;
        };
        if IMAGE.is_match(text) || chosen(&data, &key, row, |t| available.contains(t)).is_some() {
            return raw;
        }
        if !key.starts_with('Q') && outline.len() < 27000 {
            outline.push_str(&format!(
                "{} {} {}\n",
                key,
                row["anchor"].as_str().unwrap_or(""),
                text.chars().take(200).collect::<String>()
            ))
        }
    }
    if outline.is_empty() {
        return raw;
    }
    let Ok(plan) =
        retry(&outline.chars().take(9000).collect::<String>()).and_then(|raw| parse(&raw))
    else {
        return raw;
    };
    if plan["illustrations"].is_array() {
        data["illustrations"] = plan["illustrations"].clone();
        return data.to_string();
    }
    raw
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placement_is_bounded_uses_only_known_slides_and_keeps_the_draft() {
        let mut n = Note::new("课件", "");
        n.photos.push(Photo {
            id: "img".into(),
            time: 65.,
            jpeg: "x".into(),
        });
        let raw = json!({"blocks":[{"title":"演示","bullets":["看这里","第2条"]}]}).to_string();
        let result = layout(raw.clone(), &n.photos, |p| {
            assert!(p.contains("B1.1") && p.contains("B1.2"));
            Ok(json!({"illustrations":[{"target":"B1.1","slide":"1:05","caption":"图注"},{"target":"B1.2","slide":"00:01:05"}]}).to_string())
        });
        let allowed = HashSet::from(["img".to_owned()]);
        apply(&mut n, &parse(&result).unwrap(), &allowed, false).unwrap();
        assert_eq!(n.points[0].photo.as_deref(), Some("img"));
        assert_eq!(n.points[0].section, "演示");
        assert_eq!(n.points[0].caption.as_deref(), Some("图注"));
        assert!(n.points[1].photo.is_none());
        assert_eq!(
            layout(raw.clone(), &n.photos, |_| anyhow::bail!("offline")),
            raw
        );
        for v in [
            json!({"points":["A"],"illustrations":[]}),
            json!({"points":[{"text":"A","insight":{"slide":"00:01:05"}}]}),
            json!({"points":["A![图](slide:00:01:05)"]}),
        ] {
            assert_eq!(
                layout(v.to_string(), &n.photos, |_| panic!("duplicate request")),
                v.to_string()
            );
        }
        assert_eq!(time("1:60"), None);
        assert_eq!(time("file:///1:05"), None);
    }
}
