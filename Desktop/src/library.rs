use crate::egui;
// Both macOS clients use ~/FishMeeting/meetings. Directory names in the
// original library are human-readable; only the UUID in meeting.json is stable.
use crate::model::*;
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{mpsc, LazyLock, Mutex},
};
#[path = "library/legacy.rs"]
mod legacy;
const META: &str = "meeting.json";
const EXTRA: &str = "rust-state.json";
#[derive(Clone, Default)]
struct Entry {
    dir: PathBuf,
    metadata: Option<Vec<u8>>,
    transcript: String,
    minutes: String,
    names: String,
    tasks: String,
    files: Files,
}
static INDEX: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(Default::default);
pub fn directory() -> PathBuf {
    #[cfg(test)]
    {
        root().join("shared").join("meetings")
    }
    #[cfg(not(test))]
    {
        crate::platform::library_dir()
    }
}
pub fn folder(key: &str) -> PathBuf {
    INDEX
        .lock()
        .unwrap()
        .get(key)
        .map(|v| v.dir.clone())
        .unwrap_or_else(|| directory().join(key))
}
fn regular(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_file())
}
pub fn track(dir: &Path, mic: bool) -> PathBuf {
    let base = dir.join(if mic { "mic" } else { "system" });
    let wav = base.with_extension("wav");
    let m4a = base.with_extension("m4a");
    if wav
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() > 44)
    {
        return wav;
    }
    if regular(&m4a) {
        return m4a;
    }
    // The previous Windows importer kept the original as import.<ext>.
    if !mic {
        if let Some(old) = ["wav", "m4a", "mp3", "ogg", "flac", "aac", "mp4"]
            .iter()
            .map(|ext| dir.join("import").with_extension(ext))
            .find(|path| regular(path))
        {
            return old;
        }
    }
    wav
}
pub struct Loaded {
    pub notes: Vec<Note>,
    pub notice: String,
}
pub fn begin(ctx: egui::Context) -> Option<mpsc::Receiver<Loaded>> {
    if cfg!(test)
        || std::env::args_os()
            .nth(1)
            .is_some_and(|v| v == "--self-test")
    {
        return None;
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let data = scan(&directory(), &root().join("Meetings"));
        let _ = tx.send(data);
        ctx.request_repaint();
    });
    Some(rx)
}
fn dirs(base: &Path) -> Result<Vec<PathBuf>> {
    if !base.try_exists()? {
        return Ok(vec![]);
    }
    let mut paths = vec![];
    for item in fs::read_dir(base)? {
        let item = item?;
        if item.file_type()?.is_dir()
            && !item.file_name().as_encoded_bytes().starts_with(b".")
            && regular(&item.path().join(META))
        {
            paths.push(item.path())
        }
    }
    paths.sort();
    Ok(paths)
}
fn bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.is_file() => Ok(Some(fs::read(path)?)),
        _ => anyhow::bail!("无法安全读取会议文件"),
    }
}
fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn file_hash(dir: &Path, file: &str) -> Result<String> {
    Ok(bytes(&dir.join(file))?
        .as_deref()
        .map(digest)
        .unwrap_or_default())
}
fn fingerprint(obj: &impl Serialize) -> Result<String> {
    Ok(digest(&serde_json::to_vec(obj)?))
}
fn date(t: f64) -> String {
    DateTime::<Utc>::from_timestamp_millis((t * 1000.) as i64)
        .unwrap_or_default()
        .to_rfc3339_opts(SecondsFormat::Secs, true)
}
fn note_id(data: &Value) -> Result<String> {
    let key = data["id"].as_str().context("缺少会议编号")?;
    ensure!(
        uuid::Uuid::parse_str(key)?
            .hyphenated()
            .to_string()
            .eq_ignore_ascii_case(key),
        "会议编号不正确"
    );
    Ok(key.to_string())
}
#[cfg(target_os = "macos")]
fn move_old(src: &Path, dst: &Path) -> Result<()> {
    // Atomic same-volume move; do not merge or replace a preexisting directory.
    use std::ffi::CString;
    let from = CString::new(src.as_os_str().as_encoded_bytes())?;
    let to = CString::new(dst.as_os_str().as_encoded_bytes())?;
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
#[cfg(windows)]
fn move_old(src: &Path, dst: &Path) -> Result<()> {
    ensure!(!dst.try_exists()?, "已存在同名会议");
    fs::rename(src, dst)?;
    Ok(())
}
fn scan(base: &Path, old: &Path) -> Loaded {
    let mut notes = vec![];
    let mut issues = 0;
    let mut seen = HashSet::new();
    for (dir, migrate) in [(base, false), (old, true)] {
        let Ok(paths) = dirs(dir) else {
            issues += 1;
            continue;
        };
        for path in paths {
            let load = || -> Result<(Note, Entry)> {
                let raw = fs::read(path.join(META))?;
                let meta: Value = serde_json::from_slice(&raw)?;
                let key = note_id(&meta)?;
                ensure!(!seen.contains(&key.to_ascii_lowercase()), "重复的会议编号");
                let mut n = read(&path, &meta)?;
                let mut entry = Entry::capture(&path, &n, Some(raw))?;
                if migrate {
                    ensure!(
                        path.file_name() == Some(key.as_ref()) && meta["version"] == 1,
                        "旧会议格式异常"
                    );
                    crate::platform::private_dir()
                        .recursive(true)
                        .create(base)?;
                    let dest = base.join(&key);
                    move_old(&path, &dest)?;
                    entry.dir = dest;
                }
                n.active = false;
                Ok((n, entry))
            };
            match load() {
                Ok((n, entry)) => {
                    seen.insert(n.id.to_ascii_lowercase());
                    let old_style = entry.metadata.as_ref().is_some_and(|v| {
                        serde_json::from_slice::<Value>(v).is_ok_and(|m| m["startedAt"].is_null())
                    });
                    INDEX.lock().unwrap().insert(n.id.clone(), entry);
                    if old_style && save(&n).is_err() {
                        issues += 1
                    }
                    notes.push(n)
                }
                Err(_) => issues += 1,
            }
        }
    }
    notes.sort_by(|a, b| b.started.total_cmp(&a.started));
    Loaded {
        notes,
        notice: if issues == 0 {
            String::new()
        } else {
            format!("有 {issues} 项未能合并或读取，原文件已保留。请检查目录权限和重复的会议编号。")
        },
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Files {
    transcript: String,
    minutes: String,
}
impl Files {
    fn read(dir: &Path) -> Result<Self> {
        Ok(Self {
            transcript: file_hash(dir, "transcript.md")?,
            minutes: file_hash(dir, "minutes.md")?,
        })
    }
}
#[derive(Serialize)]
struct Snapshot<'a> {
    #[serde(flatten)]
    note: &'a Note,
    shared_files: &'a Files,
}
#[derive(Deserialize)]
struct Saved {
    #[serde(flatten)]
    note: Note,
    shared_files: Files,
}
impl Entry {
    fn capture(dir: &Path, n: &Note, metadata: Option<Vec<u8>>) -> Result<Self> {
        Ok(Self {
            dir: dir.into(),
            metadata,
            transcript: fingerprint(&n.lines)?,
            minutes: fingerprint(&n.points)?,
            names: fingerprint(&n.names)?,
            tasks: fingerprint(&n.tasks)?,
            files: Files::read(dir)?,
        })
    }
}
fn read(dir: &Path, meta: &Value) -> Result<Note> {
    let key = note_id(meta)?;
    if meta["startedAt"].is_null() {
        ensure!(
            meta["version"] == 1 && meta["started"].is_number() && meta["title"].is_string(),
            "未知会议格式"
        );
        return Ok(serde_json::from_value(meta.clone())?);
    }
    let files = Files::read(dir)?;
    let state = bytes(&dir.join(EXTRA))?
        .map(|v| serde_json::from_slice::<Saved>(&v))
        .transpose()?;
    let mut n = if let Some(saved) = state {
        ensure!(
            saved.note.id == key && saved.note.version == 1,
            "档案版本不符"
        );
        let mut n = saved.note;
        if saved.shared_files.transcript != files.transcript {
            n.lines = legacy::lines(dir, meta)?;
        }
        if saved.shared_files.minutes != files.minutes {
            legacy::minutes(dir, &mut n, false)?
        }
        n
    } else {
        legacy::read(dir, meta)?
    };
    n.id = key;
    n.title = meta["title"].as_str().context("标题缺失")?.into();
    n.project = meta["project"].as_str().unwrap_or_default().into();
    n.placeholder = meta["titleIsPlaceholder"].as_bool();
    n.started = DateTime::parse_from_rfc3339(meta["startedAt"].as_str().context("会议日期缺失")?)?
        .timestamp_millis() as f64
        / 1000.;
    if meta["speakerNames"].is_object() {
        n.names = serde_json::from_value(meta["speakerNames"].clone())?;
    }
    legacy::filter(&mut n, dir, meta)?;
    Ok(n)
}
fn publish(dir: &Path, file: &str, content: &str, previous: &str) -> Result<()> {
    let dest = dir.join(file);
    ensure!(
        file_hash(dir, file)? == previous,
        "文件已被更改，请重新打开应用"
    );
    if !previous.is_empty() {
        let history = dir.join("history");
        crate::platform::private_dir()
            .recursive(true)
            .create(&history)?;
        ensure!(history.symlink_metadata()?.is_dir(), "历史目录不可用");
        fs::hard_link(&dest, history.join(format!("{}-{file}", id())))?;
    }
    atomic_file(&dest, |w| Ok(w.write_all(content.as_bytes())?))
}
pub fn save(n: &Note) -> Result<()> {
    ensure!(uuid::Uuid::parse_str(&n.id).is_ok(), "会议编号不正确");
    let previous = INDEX
        .lock()
        .unwrap()
        .get(&n.id)
        .cloned()
        .unwrap_or_else(|| Entry {
            dir: directory().join(&n.id),
            ..Default::default()
        });
    let dir = &previous.dir;
    ensure!(!dir.is_symlink(), "请检查会议目录");
    let path = dir.join(META);
    ensure!(
        bytes(&path)? == previous.metadata,
        "会议已在其他窗口更改，请重新打开应用"
    );
    let mut m: Value = previous
        .metadata
        .as_ref()
        .map(|v| serde_json::from_slice(v))
        .transpose()?
        .unwrap_or(Value::Null);
    let first = m["startedAt"].is_null();
    let own = first || m["rustRecording"] == true;
    ensure!(
        own || !matches!(m["status"].as_str(), Some("recording" | "processing")),
        "这场会议还在旧版处理中，请结束后重新打开"
    );
    if !first && !n.active {
        let disk = Files::read(dir)?;
        ensure!(
            disk.transcript == previous.files.transcript && disk.minutes == previous.files.minutes,
            "转写或纪要已在其他窗口更改，请重新打开应用"
        );
    }
    if first {
        m = json!({"id":n.id,"startedAt":date(n.started),"language":"auto","providers":[],"cloudUsage":[],"finalized":false,"rustRecording":true});
    }
    m["title"] = json!(n.title);
    m["titleIsPlaceholder"] = json!(n.placeholder);
    m["project"] = if n.project.is_empty() {
        Value::Null
    } else {
        json!(n.project)
    };
    if own {
        m["status"] = json!(if n.active { "recording" } else { "completed" });
        if !n.active && m["endedAt"].is_null() {
            let end = n.lines.last().map(|l| l.end).unwrap_or_default();
            let audio = ["mic.wav", "system.wav"]
                .iter()
                .filter_map(|s| hound::WavReader::open(dir.join(s)).ok())
                .map(|w| w.duration() as f64 / w.spec().sample_rate as f64)
                .fold(end, f64::max);
            m["endedAt"] = json!(date(n.started + audio));
        }
    }
    let mut files = previous.files.clone();
    if first || previous.names != fingerprint(&n.names)? {
        m["speakerNames"] = json!(n.names)
    }
    if !n.active {
        if (own && files.transcript.is_empty() || previous.transcript != fingerprint(&n.lines)?)
            && !n.lines.is_empty()
        {
            let mut text = String::new();
            for line in &n.lines {
                text += &format!(
                    "[{}] {}：{}\n",
                    stamp(line.start),
                    line.speaker.replace(['\n', '\r'], " "),
                    line.text.replace(['\n', '\r'], " ")
                );
            }
            publish(dir, "transcript.md", &text, &files.transcript)?;
            files.transcript = digest(text.as_bytes());
            if let Some(obj) = m.as_object_mut() {
                obj.remove("transcriptSource");
                obj.remove("speakerOverrides");
            }
        }
        if (own && files.minutes.is_empty()
            || previous.minutes != fingerprint(&n.points)?
            || (own && previous.tasks != fingerprint(&n.tasks)?))
            && !n.points.is_empty()
        {
            let text = crate::minutes::document::markdown(n);
            publish(dir, "minutes.md", &text, &files.minutes)?;
            files.minutes = digest(text.as_bytes());
        }
    }
    write(
        &dir.join(EXTRA),
        &Snapshot {
            note: n,
            shared_files: &files,
        },
    )?;
    if first && previous.metadata.is_some() && !dir.join("rust-v1.json").exists() {
        fs::hard_link(&path, dir.join("rust-v1.json"))?
    }
    ensure!(
        bytes(&path)? == previous.metadata,
        "会议已在其他窗口更改，请重新打开应用"
    );
    write(&path, &m)?;
    let entry = Entry {
        metadata: Some(serde_json::to_vec(&m)?),
        dir: dir.clone(),
        files,
        transcript: fingerprint(&n.lines)?,
        minutes: fingerprint(&n.points)?,
        names: fingerprint(&n.names)?,
        tasks: fingerprint(&n.tasks)?,
    };
    INDEX.lock().unwrap().insert(n.id.clone(), entry);
    Ok(())
}

#[cfg(test)]
pub(crate) fn reload_test_note(path: &Path) -> Result<Note> {
    read(path, &serde_json::from_slice(&fs::read(path.join(META))?)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (PathBuf, PathBuf, PathBuf) {
        let base = root().join(id());
        (base.join("shared"), base.join("rust"), base)
    }
    #[test]
    fn swift_archive_roundtrip() {
        let (base, old, all) = fixture();
        let key = id();
        let dir = base.join("2026-10-02 评审");
        let meta = json!({"id":key,"title":"项目评审","project":"产品","status":"completed","startedAt":"2026-10-02T01:02:03Z","preserve":{"n":7},"speakerNames":{"说话人 1":"甲"},"speakerOverrides":{"00:00:13#1":"乙"},"excludedRanges":[{"start":20,"end":30}]});
        write(&dir.join(META), &meta).unwrap();
        let transcript =
            "[00:00:08] 说话人 1：介绍\n[00:00:13] 说话人 1：好的\n[00:00:22] 说话人 2：私人\n";
        fs::write(dir.join("transcript.md"), transcript).unwrap();
        fs::write(dir.join("minutes.md"), "## 结论\n- 确认排期").unwrap();
        fs::write(dir.join("system.m4a"), [1; 100]).unwrap();
        fs::create_dir(dir.join("slides")).unwrap();
        for ms in [9500, 10100, 23000] {
            fs::write(dir.join(format!("slides/{ms}.jpg")), [1; 8]).unwrap()
        }
        write(&dir.join("insight-edits.json"), &json!({"hidden":[10100]})).unwrap();
        let mut n = scan(&base, &old).notes.remove(0);
        assert_eq!(n.lines.len(), 2);
        assert_eq!(n.lines[1].speaker, "乙");
        assert_eq!(n.photos.len(), 1);
        assert_eq!(n.photos[0].time, 9.5);
        assert_eq!(n.speaker("说话人 1"), "甲");
        assert_eq!(n.points[0].text, "确认排期");
        assert_eq!(track(&folder(&key), false), dir.join("system.m4a"));
        assert!(!dir.join(EXTRA).exists());
        n.project = "迭代".into();
        n.names.insert("说话人 1".into(), "小林".into());
        n.save().unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("transcript.md")).unwrap(),
            transcript
        );
        let mut m: Value = serde_json::from_slice(&fs::read(dir.join(META)).unwrap()).unwrap();
        assert_eq!(m["preserve"]["n"], 7);
        assert_eq!(m["project"], "迭代");
        assert_eq!(m["speakerNames"]["说话人 1"], "小林");
        m["title"] = json!("其他客户端修改");
        write(&dir.join(META), &m).unwrap();
        assert!(n.save().is_err());
        fs::write(dir.join("transcript.md"), "[00:00:10] 甲：新内容").unwrap();
        let n = scan(&base, &old).notes.remove(0);
        assert_eq!(n.title, "其他客户端修改");
        assert_eq!(n.lines[0].text, "新内容");
        fs::remove_dir_all(all).unwrap()
    }
    #[test]
    fn windows_import_remains_playable_after_migration() {
        let (base, old, all) = fixture();
        let n = Note::new("导入录音", "测试");
        let src = old.join(&n.id);
        write(&src.join(META), &n).unwrap();
        let mut wave = hound::WavWriter::create(
            src.join("import.wav"),
            hound::WavSpec {
                channels: 1,
                sample_rate: 16000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for i in 0..32000 {
            wave.write_sample((i % 1800) as i16).unwrap()
        }
        wave.finalize().unwrap();
        let l = scan(&base, &old);
        assert_eq!(l.notes.len(), 1);
        let dir = folder(&n.id);
        assert_eq!(track(&dir, false), dir.join("import.wav"));
        assert_eq!(
            crate::audio::decoder(&track(&dir, false)).unwrap().count(),
            32000
        );
        assert!(!track(&dir, true).is_file());
        fs::remove_dir_all(all).unwrap();
    }
    #[test]
    fn previous_rust_moves_once_never_overwrites() {
        let (base, old, all) = fixture();
        let n = Note::new("讨论", "设计");
        let src = old.join(&n.id);
        let target = base.join(&n.id);
        write(&src.join(META), &n).unwrap();
        fs::write(src.join("system.wav"), [2; 1024]).unwrap();
        for _ in 0..2 {
            let l = scan(&base, &old);
            assert_eq!(l.notes.len(), 1);
            assert!(l.notice.is_empty(), "{}", l.notice)
        }
        assert_eq!(folder(&n.id), target);
        assert!(!src.exists());
        assert_eq!(fs::read(target.join("system.wav")).unwrap(), [2; 1024]);
        assert!(target.join("rust-v1.json").is_file());
        write(&src.join(META), &n).unwrap();
        let l = scan(&base, &old);
        assert_eq!(l.notes.len(), 1);
        assert!(!l.notice.is_empty());
        assert!(src.is_dir());
        fs::remove_dir_all(all).unwrap()
    }
    #[test]
    #[ignore = "explicit archive and empty output directory required"]
    fn export_existing_archive() {
        use crate::export::{save, Content, Format};
        let source = PathBuf::from(std::env::var_os("FISHMEETING_ARCHIVE").unwrap());
        let out = PathBuf::from(std::env::var_os("FISHMEETING_EXPORT_DIR").unwrap());
        crate::platform::private_dir().create(&out).unwrap();
        let metadata = fs::read(source.join(META)).unwrap();
        let note = read(&source, &serde_json::from_slice(&metadata).unwrap()).unwrap();
        for content in [Content::Minutes, Content::Transcript] {
            for format in [Format::Markdown, Format::Word] {
                let path = out.join(content.filename(&note.title, format));
                save(&note, content, format, &path).unwrap();
                assert!(path.metadata().unwrap().len() > 0);
            }
        }
        assert_eq!(metadata, fs::read(source.join(META)).unwrap());
    }

    #[test]
    #[cfg(target_os = "macos")]
    #[ignore = "explicit local read-only compatibility check"]
    fn existing_archive() {
        let archive = PathBuf::from(std::env::var_os("HOME").unwrap()).join("FishMeeting/meetings");
        let mut stats = [0_usize; 9];
        for path in dirs(&archive).unwrap() {
            let m: Value = serde_json::from_slice(&fs::read(path.join(META)).unwrap()).unwrap();
            let n = read(&path, &m).unwrap();
            stats[0] += 1;
            stats[1] += n.lines.len();
            stats[2] += n.points.len();
            stats[3] += n.tasks.len();
            stats[4] += n.photos.len();
            let doc = crate::minutes::document::outline(&n.points, &n.lines, &n.photos, &n.tasks);
            stats[7] += doc
                .chapters
                .iter()
                .flat_map(|c| &c.paragraphs)
                .filter(|p| p.source.is_some())
                .count();
            stats[8] += n.photos.len() - doc.remaining.len();
            stats[5] += n.chat.len() / 2;
            if path.join("transcript.md").is_file() {
                assert!(!n.lines.is_empty())
            }
            if path.join("minutes.md").is_file() {
                assert!(!n.points.is_empty())
            }
            let p = track(&path, false);
            if p.is_file() {
                use rodio::Source;
                let mut sound = crate::audio::decoder(&p).unwrap();
                if let Some(line) = n.lines.first() {
                    sound
                        .try_seek(std::time::Duration::from_secs_f64(line.start))
                        .unwrap();
                }
                assert!(sound.next().is_some());
                stats[6] += 1;
            }
        }
        eprintln!("archive counts {stats:?}");
    }
}
