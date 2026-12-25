//! Export the same ordered chapters and selected illustrations as the meeting view.
//! Neither renderer receives chat, recordings, the full gallery or model settings.
use crate::{minutes::document, model::*, platform};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io::Write, path::Path};

mod docx;
mod markdown;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Content {
    Minutes,
    Transcript,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Word,
    Markdown,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Word => "docx",
            Self::Markdown => "md",
        }
    }
}

impl Content {
    pub fn label(self) -> &'static str {
        match self {
            Self::Minutes => "会议纪要",
            Self::Transcript => "完整转写",
        }
    }
    pub fn available(self, note: &Note) -> bool {
        match self {
            Self::Minutes => !note.points.is_empty() || !note.tasks.is_empty(),
            Self::Transcript => !note.lines.is_empty(),
        }
    }
    pub fn filename(self, title: &str, format: Format) -> String {
        let clean: String = title
            .chars()
            .map(|c| {
                if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .take(64)
            .collect();
        let clean = clean.trim_matches([' ', '.']);
        let title = if clean.is_empty() {
            "未命名会议"
        } else {
            clean
        };
        format!("{title}-{}.{}", self.label(), format.extension())
    }
}

struct Document<'a> {
    title: &'a str,
    meta: String,
    blocks: Vec<Block<'a>>,
    figures: Vec<Figure>,
}

enum Block<'a> {
    Heading(String),
    Point {
        text: &'a str,
        lead: bool,
        time: Option<String>,
    },
    Figure(usize),
    Detail(&'a str),
    Task {
        done: bool,
        text: String,
    },
    Speech {
        speaker: &'a str,
        time: String,
        text: &'a str,
    },
}

struct Figure {
    bytes: Vec<u8>,
    ext: &'static str,
    width: u32,
    height: u32,
    caption: String,
}

impl Figure {
    fn new(photo: &Photo, caption: Option<&str>) -> Result<Self> {
        let bytes = STANDARD.decode(&*photo.jpeg)?;
        let image = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format()?;
        let ext = match image.format() {
            Some(image::ImageFormat::Jpeg) => "jpg",
            Some(image::ImageFormat::Png) => "png",
            _ => anyhow::bail!("不支持的图片格式"),
        };
        let (width, height) = image.into_dimensions()?;
        ensure!(width > 0 && height > 0, "图片尺寸无效");
        let label = caption
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("会议画面");
        Ok(Self {
            bytes,
            ext,
            width,
            height,
            caption: format!("{}　{label}", stamp(photo.time)),
        })
    }
}

fn compose(note: &Note, content: Content) -> Result<Document<'_>> {
    ensure!(content.available(note), "暂无可导出的{}", content.label());
    let mut meta = vec![content.label().to_owned()];
    if let Some(dt) = chrono::DateTime::from_timestamp_millis((note.started * 1000.) as i64) {
        meta.push(
            dt.with_timezone(&chrono::Local)
                .format("%Y 年 %-m 月 %-d 日 %H:%M")
                .to_string(),
        );
    }
    if !note.project.is_empty() {
        meta.push(note.project.clone());
    }
    if !note.lines.is_empty() {
        let count = note
            .lines
            .iter()
            .map(|l| note.speaker(&l.speaker))
            .collect::<HashSet<_>>()
            .len();
        meta.push(format!("{count} 位发言人，{} 段发言", note.lines.len()));
    }
    let mut doc = Document {
        title: &note.title,
        meta: meta.join("　"),
        blocks: vec![],
        figures: vec![],
    };
    if content == Content::Transcript {
        doc.blocks.extend(note.lines.iter().map(|l| Block::Speech {
            time: stamp(l.start),
            speaker: note.speaker(&l.speaker),
            text: &l.text,
        }));
        return Ok(doc);
    }
    let mut section = 0;
    for chapter in document::outline(&note.points, &note.lines, &note.photos, &note.tasks).chapters
    {
        let title = if chapter.kind == document::Kind::Topic {
            section += 1;
            format!("{section:02}　{}", chapter.title)
        } else {
            chapter.title.to_owned()
        };
        doc.blocks.push(Block::Heading(title));
        for para in chapter.paragraphs {
            let p = para.point;
            let after = p.after.as_deref().filter(|s| !s.trim().is_empty());
            doc.blocks.push(Block::Point {
                text: &p.text,
                lead: para.image.is_some() || after.is_some(),
                time: para.source.map(|line| stamp(line.start)),
            });
            if let Some(index) = para.image {
                let photo = &note.photos[index];
                let figure = Figure::new(photo, p.caption.as_deref())
                    .with_context(|| format!("无法读取 {} 的会议画面", stamp(photo.time)))?;
                doc.blocks.push(Block::Figure(doc.figures.len()));
                doc.figures.push(figure);
            }
            if let Some(s) = after {
                doc.blocks.push(Block::Detail(s));
            }
        }
    }
    if !note.tasks.is_empty() {
        doc.blocks.push(Block::Heading("行动项".into()));
        for t in &note.tasks {
            let mut text = t.text.clone();
            for (name, s) in [("负责人", &t.owner), ("截止", &t.deadline)] {
                if let Some(v) = s.as_deref().filter(|s| !s.trim().is_empty()) {
                    text.push_str(&format!("　{name} {v}"));
                }
            }
            doc.blocks.push(Block::Task { done: t.done, text });
        }
    }
    Ok(doc)
}

pub fn save(note: &Note, content: Content, format: Format, path: &Path) -> Result<()> {
    ensure!(
        path.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case(format.extension())),
        "请使用 .{} 文件扩展名",
        format.extension()
    );
    let parent = path.parent().context("未选择保存目录")?.canonicalize()?;
    if let Ok(archive) = crate::library::directory().canonicalize() {
        ensure!(!parent.starts_with(archive), "请选择会议库以外的保存位置");
    }
    let doc = compose(note, content)?;
    match format {
        Format::Word => atomic_file(path, |file| docx::write(&doc, file)),
        Format::Markdown => markdown::save(&doc, path),
    }
}

#[cfg(test)]
mod tests;
