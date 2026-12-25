use super::*;
use std::io::{Cursor, Read};
use zip::ZipArchive;

fn sample() -> Note {
    let mut image = Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(80, 45)
        .write_to(&mut image, image::ImageFormat::Png)
        .unwrap();
    let mut note = Note::new("组会 <A&B>", "研究项目");
    note.chat.push("PRIVATE".into());
    note.names.insert("1".into(), "阿明".into());
    note.lines.push(Line {
        id: "source".into(),
        start: 3661.2,
        end: 3662.4,
        speaker: "1".into(),
        text: "A & B\n<比较> *问题* ![图](https://example.org/)".into(),
        words: Default::default(),
    });
    note.photos.push(Photo {
        id: "picked".into(),
        time: 3659.,
        jpeg: STANDARD.encode(image.into_inner()).into(),
    });
    note.photos.push(Photo {
        id: "other".into(),
        time: 3670.,
        jpeg: "PRIVATE".into(),
    });
    note.points.push(Point {
        id: "p1".into(),
        text: "保留 A < B".into(),
        section: "指标".into(),
        photo: Some("picked".into()),
        after: Some("解释".into()),
        caption: Some("原图 & 标注".into()),
        anchor: Some("source".into()),
        ..Default::default()
    });
    note.points.push(Point {
        text: "小结".into(),
        section: "会议概览".into(),
        ..Default::default()
    });
    note.tasks.push(Todo {
        id: "task".into(),
        text: "再验证".into(),
        done: true,
        owner: Some("李老师".into()),
        deadline: Some("周五".into()),
        provisional: false,
    });
    note
}

fn output() -> std::path::PathBuf {
    let dir = root().join(id());
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn portable_markdown_reuses_only_selected_photos_and_preserves_other_files() {
    let dir = output();
    let note = sample();
    let md = dir.join("示例.md");
    let save_md = || save(&note, Content::Minutes, Format::Markdown, &md);
    save_md().unwrap();
    let text = fs::read_to_string(&md).unwrap();
    assert!(text.contains("01:01:01") && text.contains("01:00:59"));
    let pos = |s: &str| text.find(s).unwrap();
    assert!(
        pos("会议概览") < pos("01　指标") && pos("![") < pos("原图") && pos("原图") < pos("解释")
    );
    assert!(text.contains("- [x] 再验证　负责人 李老师　截止 周五"));
    assert!(!text.contains("PRIVATE") && !text.contains("https://"));
    let rel = text.split_once("](").unwrap().1.split_once(')').unwrap().0;
    let image = dir.join(rel);
    assert_eq!(
        fs::read(&image).unwrap(),
        STANDARD.decode(&*note.photos[0].jpeg).unwrap()
    );
    save_md().unwrap();
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::write(&image, "user data").unwrap();
    fs::write(&md, "old").unwrap();
    assert!(save_md().is_err());
    assert_eq!(fs::read_to_string(&image).unwrap(), "user data");
    assert_eq!(fs::read_to_string(&md).unwrap(), "old");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn word_is_self_contained_and_transcript_has_no_meeting_images() {
    let dir = output();
    let note = sample();
    for content in [Content::Minutes, Content::Transcript] {
        let path = dir.join(content.filename(&note.title, Format::Word));
        save(&note, content, Format::Word, &path).unwrap();
        let mut z = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        let mut body = String::new();
        z.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut body)
            .unwrap();
        let mut rels = String::new();
        z.by_name("word/_rels/document.xml.rels")
            .unwrap()
            .read_to_string(&mut rels)
            .unwrap();
        assert!(body.contains("组会 &lt;A&amp;B&gt;"));
        assert!(body.contains("01:01:01") && !body.contains("PRIVATE"));
        assert!(!rels.contains("External"));
        if content == Content::Minutes {
            assert_eq!(
                z.file_names()
                    .filter(|n| n.starts_with("word/media/"))
                    .count(),
                1
            );
            assert!(rels.contains("media/image1.png"));
            assert!(body.contains("r:embed=\"image1\"") && body.contains("Heading1"));
            assert!(body.contains("原图 &amp; 标注") && body.contains("已完成　再验证"));
            assert!(!body.contains("example.org"));
        } else {
            assert!(
                body.contains("阿明") && body.contains("A &amp; B") && body.contains("<w:br/>")
            );
            assert!(!body.contains("小结") && !body.contains("再验证"));
            assert!(!z.file_names().any(|n| n.starts_with("word/media/")));
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn transcript_uses_resolved_names_and_keeps_markdown_literal() {
    let dir = output();
    let mut note = sample();
    note.photos[0].jpeg = "broken".into();
    let path = dir.join("发言.md");
    save(&note, Content::Transcript, Format::Markdown, &path).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("`01:01:01`　**阿明**"));
    assert!(text.contains(r"\*问题\* !\[图\]") && text.contains("&lt;比较&gt;"));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn empty_content_wrong_format_and_corrupt_images_never_replace_a_file() {
    let dir = output();
    let dest = dir.join("纪要.docx");
    fs::write(&dest, "previous").unwrap();
    let mut note = Note::new("test", "");
    assert!(save(&note, Content::Minutes, Format::Word, &dest).is_err());
    note = sample();
    assert!(save(&note, Content::Minutes, Format::Markdown, &dest).is_err());
    note.photos[0].jpeg = "broken".into();
    assert!(save(&note, Content::Minutes, Format::Word, &dest).is_err());
    assert_eq!(fs::read_to_string(&dest).unwrap(), "previous");
    assert_eq!(
        Content::Minutes.filename(" ../a:b?\n", Format::Word),
        "_a_b__-会议纪要.docx"
    );
    fs::remove_dir_all(dir).unwrap();
}
