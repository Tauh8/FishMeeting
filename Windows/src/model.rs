#[cfg(windows)]
use anyhow::ensure;
use anyhow::Result;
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
#[cfg(target_os = "macos")]
pub fn root() -> PathBuf {
    #[cfg(test)]
    {
        std::env::temp_dir().join(format!("fm-tests-{}", std::process::id()))
    }
    #[cfg(not(test))]
    PathBuf::from(std::env::var_os("HOME").expect("HOME"))
        .join("Library/Application Support/fishmeeting-rust")
}
#[cfg(windows)]
pub fn root() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("FishMeeting")
}
pub fn folder(id: &str) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        crate::library::folder(id)
    }
    #[cfg(windows)]
    root().join("Meetings").join(id)
}
pub fn stamp(t: f64) -> String {
    let s = t as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(target_os = "macos")]
#[derive(Serialize, Deserialize, Clone)]
pub struct TimedWord {
    pub text: String,
    pub start: f64,
    pub end: f64,
}
#[cfg(target_os = "macos")]
fn no_words(words: &[TimedWord]) -> bool {
    words.is_empty()
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Line {
    #[cfg(target_os = "macos")]
    #[serde(default, skip_serializing_if = "no_words")]
    pub words: std::sync::Arc<[TimedWord]>,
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
    #[cfg(windows)]
    pub jpeg: String,
    #[cfg(target_os = "macos")]
    pub jpeg: std::sync::Arc<str>,
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Point {
    pub id: String,
    pub text: String,
    pub photo: Option<String>,
    pub caption: Option<String>,
    pub after: Option<String>,
    #[cfg(target_os = "macos")]
    #[serde(default)]
    pub section: String,
    #[cfg(target_os = "macos")]
    #[serde(default)]
    pub tags: Vec<String>,
    #[cfg(target_os = "macos")]
    #[serde(default)]
    pub anchor: Option<String>,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Todo {
    pub id: String,
    pub text: String,
    pub done: bool,
    #[cfg(target_os = "macos")]
    pub owner: Option<String>,
    #[cfg(target_os = "macos")]
    pub deadline: Option<String>,
    #[cfg(target_os = "macos")]
    #[serde(default)]
    pub provisional: bool,
}
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Note {
    pub version: u32,
    pub id: String,
    pub title: String,
    #[cfg(target_os = "macos")]
    pub placeholder: Option<bool>,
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
    #[cfg(target_os = "macos")]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<crate::vocabulary::Candidate>,
    #[cfg(target_os = "macos")]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub thread_starts: Vec<usize>,
}
impl Note {
    pub fn new(title: &str, project: &str) -> Self {
        Self {
            version: 1,
            id: id(),
            started: now(),
            #[cfg(target_os = "macos")]
            placeholder: Some(title.trim().is_empty()),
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
        #[cfg(target_os = "macos")]
        {
            crate::library::save(self)
        }
        #[cfg(windows)]
        write(&folder(&self.id).join("meeting.json"), self)
    }
    #[cfg(windows)]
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
    #[cfg(target_os = "macos")]
    pub tts: crate::speech::VoiceOptions,
    #[cfg(target_os = "macos")]
    pub file_key: String,
    #[cfg(target_os = "macos")]
    pub routes: BTreeMap<String, crate::providers::Route>,
    #[cfg(target_os = "macos")]
    pub template: String,
    #[cfg(target_os = "macos")]
    pub live_asr: crate::audio::LiveOptions,
    #[cfg(target_os = "macos")]
    pub file_asr: crate::audio::FileOptions,
    pub model: String,
    pub key: String,
    pub base: String,
    pub names: String,
    pub words: BTreeMap<String, String>,
    #[cfg(target_os = "macos")]
    pub ignored: BTreeMap<String, std::collections::BTreeSet<String>>,
    pub images: bool,
    pub detect: bool,
    #[cfg(target_os = "macos")]
    pub alerts_off: bool,
    #[cfg(target_os = "macos")]
    pub strong_alert: bool,
    #[cfg(target_os = "macos")]
    pub projects: Vec<String>,
    #[cfg(target_os = "macos")]
    pub summary_language: usize,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            speech: String::new(),
            #[cfg(target_os = "macos")]
            tts: Default::default(),
            #[cfg(target_os = "macos")]
            file_key: String::new(),
            #[cfg(target_os = "macos")]
            routes: Default::default(),
            #[cfg(target_os = "macos")]
            template: String::new(),
            #[cfg(target_os = "macos")]
            live_asr: Default::default(),
            #[cfg(target_os = "macos")]
            file_asr: Default::default(),
            model: "deepseek-chat".into(),
            key: String::new(),
            base: "https://api.deepseek.com".into(),
            names: String::new(),
            words: BTreeMap::new(),
            #[cfg(target_os = "macos")]
            ignored: BTreeMap::new(),
            images: false,
            detect: true,
            #[cfg(target_os = "macos")]
            alerts_off: false,
            #[cfg(target_os = "macos")]
            strong_alert: false,
            #[cfg(target_os = "macos")]
            projects: Vec::new(),
            #[cfg(target_os = "macos")]
            summary_language: 0,
        }
    }
}
impl Config {
    #[cfg(target_os = "macos")]
    pub fn terms(&self, project: &str) -> Vec<String> {
        crate::vocabulary::Vocabulary::new(self, project)
            .terms
            .into_iter()
            .map(|t| t.word)
            .collect()
    }
    #[cfg(windows)]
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
#[cfg(target_os = "macos")]
pub fn write(path: &Path, obj: &impl Serialize) -> Result<()> {
    atomic_file(path, |writer| {
        serde_json::to_writer(writer, obj)?;
        Ok(())
    })
}
#[cfg(target_os = "macos")]
pub fn atomic_file(
    path: &Path,
    encode: impl FnOnce(&mut std::io::BufWriter<&mut std::fs::File>) -> Result<()>,
) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("{}.tmp", id()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        {
            let mut writer = std::io::BufWriter::with_capacity(64 * 1024, &mut file);
            encode(&mut writer)?;
            writer.flush()?;
        }
        file.sync_all()?;
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
#[cfg(windows)]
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
            #[cfg(target_os = "macos")]
            words: Default::default(),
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
