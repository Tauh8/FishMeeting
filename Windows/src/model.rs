use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn id() -> String {
    uuid::Uuid::new_v4().to_string().to_uppercase()
}
pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
pub fn root() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("FishMeeting")
}
pub fn folder(id: &str) -> PathBuf {
    root().join("Meetings").join(id)
}
pub fn stamp(t: f64) -> String {
    let s = t as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Line {
    pub id: String,
    pub start: f64,
    pub end: f64,
    pub speaker: String,
    pub text: String,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Photo {
    pub id: String,
    pub time: f64,
    pub jpeg: String,
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Point {
    pub id: String,
    pub text: String,
    pub photo: Option<String>,
    pub caption: Option<String>,
    pub after: Option<String>,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Todo {
    pub id: String,
    pub text: String,
    pub done: bool,
}
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Note {
    pub version: u32,
    pub id: String,
    pub title: String,
    pub project: String,
    pub started: f64,
    pub active: bool,
    pub lines: Vec<Line>,
    pub points: Vec<Point>,
    pub photos: Vec<Photo>,
    pub tasks: Vec<Todo>,
    pub audio_bytes: u64,
    pub names: BTreeMap<String, String>,
    pub chat: Vec<String>,
}
impl Note {
    pub fn new(title: &str, project: &str) -> Self {
        Self {
            version: 1,
            id: id(),
            started: now(),
            title: if title.trim().is_empty() {
                "未命名会议".into()
            } else {
                title.trim().into()
            },
            project: project.trim().into(),
            ..Default::default()
        }
    }
    pub fn speaker<'a>(&'a self, key: &'a str) -> &'a str {
        self.names.get(key).map(String::as_str).unwrap_or(key)
    }
    pub fn transcript(&self) -> String {
        self.lines
            .iter()
            .map(|l| {
                format!(
                    "[{}] {}：{}\n",
                    stamp(l.start),
                    self.speaker(&l.speaker),
                    l.text
                )
            })
            .collect()
    }
    pub fn save(&self) -> Result<()> {
        write(&folder(&self.id).join("meeting.json"), self)
    }
    pub fn load_all() -> Vec<Self> {
        let mut items: Vec<Self> = fs::read_dir(root().join("Meetings"))
            .into_iter()
            .flatten()
            .filter_map(|f| {
                let f = f.ok()?;
                let mut n: Self =
                    serde_json::from_slice(&fs::read(f.path().join("meeting.json")).ok()?).ok()?;
                if n.version != 1
                    || uuid::Uuid::parse_str(&n.id).is_err()
                    || f.file_name() != std::ffi::OsStr::new(&n.id)
                {
                    return None;
                }
                n.active = false;
                Some(n)
            })
            .collect();
        items.sort_by(|a, b| b.started.total_cmp(&a.started));
        items
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub speech: String,
    pub model: String,
    pub key: String,
    pub base: String,
    pub names: String,
    pub words: BTreeMap<String, String>,
    pub images: bool,
    pub detect: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            speech: String::new(),
            model: "deepseek-chat".into(),
            key: String::new(),
            base: "https://api.deepseek.com".into(),
            names: String::new(),
            words: BTreeMap::new(),
            images: false,
            detect: true,
        }
    }
}
impl Config {
    pub fn terms(&self, project: &str) -> Vec<String> {
        self.words
            .iter()
            .filter(|(k, _)| k.is_empty() || k.as_str() == project)
            .flat_map(|(_, v)| v.split([',', '，', '\n']))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(5000)
            .map(String::from)
            .collect()
    }
}
pub fn write(path: &Path, obj: &impl Serialize) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    fs::create_dir_all(path.parent().unwrap())?;
    let temp = path.with_extension(format!("{}.tmp", id()));
    fs::write(&temp, serde_json::to_vec(obj)?)?;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let src = wide(&temp);
    let dst = wide(path);
    ensure!(
        unsafe {
            MoveFileExW(
                src.as_ptr(),
                dst.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } != 0,
        "本机保存失败"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meeting_round_trip_preserves_project_speakers_and_timing() {
        let mut note = Note::new(" 课程 ", " 语文 ");
        note.names.insert("1".into(), "老师".into());
        note.lines.push(Line {
            id: id(),
            start: 3661.5,
            end: 3664.,
            speaker: "1".into(),
            text: "今天先讲到这里。".into(),
        });
        let restored: Note = serde_json::from_slice(&serde_json::to_vec(&note).unwrap()).unwrap();
        assert_eq!(restored.project, "语文");
        assert_eq!(restored.title, "课程");
        assert_eq!(restored.transcript(), "[01:01:01] 老师：今天先讲到这里。\n");
    }

    #[test]
    fn untitled_meeting_has_valid_id_and_display_title() {
        let note = Note::new(" ", "");
        assert!(uuid::Uuid::parse_str(&note.id).is_ok());
        assert_eq!(note.title, "未命名会议");
        assert!(note.transcript().is_empty());
    }
}
