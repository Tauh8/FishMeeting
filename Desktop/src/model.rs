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

pub fn root() -> PathBuf {
    #[cfg(test)]
    {
        std::env::temp_dir().join(format!("fm-tests-{}", std::process::id()))
    }
    #[cfg(not(test))]
    crate::platform::root()
}
pub fn folder(id: &str) -> PathBuf {
    {
        crate::library::folder(id)
    }
}
pub fn stamp(t: f64) -> String {
    let s = t as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[derive(Serialize, Deserialize, Clone)]
pub struct TimedWord {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

fn no_words(words: &[TimedWord]) -> bool {
    words.is_empty()
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Line {
    #[serde(default, skip_serializing_if = "no_words")]
    pub words: std::sync::Arc<[TimedWord]>,
    pub id: String,
    pub start: f64,
    pub end: f64,
    pub speaker: String,
    pub text: String,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Revisit {
    pub photo: String,
    pub time: f64,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Photo {
    pub id: String,
    pub time: f64,
    pub jpeg: std::sync::Arc<str>,
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Point {
    pub id: String,
    pub text: String,
    pub photo: Option<String>,
    pub caption: Option<String>,
    pub after: Option<String>,

    #[serde(default)]
    pub section: String,

    #[serde(default)]
    pub tags: Vec<String>,

    #[serde(default)]
    pub anchor: Option<String>,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Todo {
    pub id: String,
    pub text: String,
    pub done: bool,
    pub owner: Option<String>,
    pub deadline: Option<String>,

    #[serde(default)]
    pub provisional: bool,
}
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Note {
    pub version: u32,
    pub id: String,
    pub title: String,
    pub placeholder: Option<bool>,
    pub project: String,
    pub started: f64,
    pub active: bool,
    pub lines: Vec<Line>,
    pub points: Vec<Point>,
    pub photos: Vec<Photo>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub revisits: Vec<Revisit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<crate::materials::Material>,
    pub tasks: Vec<Todo>,
    pub audio_bytes: u64,
    pub names: BTreeMap<String, String>,
    pub chat: Vec<String>,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<crate::vocabulary::Candidate>,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub thread_starts: Vec<usize>,
}
impl Note {
    pub fn new(title: &str, project: &str) -> Self {
        Self {
            version: 1,
            id: id(),
            started: now(),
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
    pub fn revisit_context(&self) -> String {
        let mut out = String::new();
        for r in &self.revisits {
            if let Some(p) = self.photos.iter().find(|p| p.id == r.photo) {
                out.push_str(&format!(
                    "{} 再次讲解 {} 的画面，引用原图时间，不重复配图。\n",
                    stamp(r.time),
                    stamp(p.time)
                ));
            }
        }
        out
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
        {
            crate::library::save(self)
        }
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub setup_seen: bool,
    pub speech: String,
    pub tts: crate::speech::VoiceOptions,
    pub file_key: String,
    pub routes: BTreeMap<String, crate::providers::Route>,
    pub template: String,
    pub live_asr: crate::audio::LiveOptions,
    pub file_asr: crate::audio::FileOptions,
    pub model: String,
    pub key: String,
    pub base: String,
    pub names: String,
    pub words: BTreeMap<String, String>,
    pub ignored: BTreeMap<String, std::collections::BTreeSet<String>>,
    pub images: bool,
    pub detect: bool,
    pub alerts_off: bool,
    pub strong_alert: bool,
    pub projects: Vec<String>,
    pub summary_language: usize,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            setup_seen: false,
            speech: String::new(),
            tts: Default::default(),
            file_key: String::new(),
            routes: Default::default(),
            template: String::new(),
            live_asr: Default::default(),
            file_asr: Default::default(),
            model: "deepseek-chat".into(),
            key: String::new(),
            base: "https://api.deepseek.com".into(),
            names: String::new(),
            words: BTreeMap::new(),
            ignored: BTreeMap::new(),
            images: true,
            detect: true,
            alerts_off: false,
            strong_alert: false,
            projects: Vec::new(),
            summary_language: 0,
        }
    }
}
impl Config {
    pub fn vocabulary(&self, project: &str) -> crate::vocabulary::Vocabulary {
        crate::vocabulary::Vocabulary::new(self, project)
    }
    pub fn terms(&self, project: &str) -> Vec<String> {
        self.vocabulary(project).into_words()
    }
}

pub fn write(path: &Path, obj: &impl Serialize) -> Result<()> {
    atomic_file(path, |writer| {
        serde_json::to_writer(writer, obj)?;
        Ok(())
    })
}

pub fn atomic_file(
    path: &Path,
    encode: impl FnOnce(&mut std::io::BufWriter<&mut std::fs::File>) -> Result<()>,
) -> Result<()> {
    use std::io::Write;

    crate::platform::private_dir()
        .recursive(true)
        .create(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("{}.tmp", id()));
    let mut file = crate::platform::private_file()
        .create_new(true)
        .write(true)
        .open(&tmp)?;
    let write_result = (|| -> Result<()> {
        {
            let mut writer = std::io::BufWriter::with_capacity(64 * 1024, &mut file);
            encode(&mut writer)?;
            writer.flush()?;
        }
        file.sync_all()?;
        Ok(())
    })();
    drop(file);
    let result = write_result.and_then(|()| {
        fs::rename(&tmp, path)?;
        Ok(())
    });
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_minutes_default_on_but_respect_explicit_opt_out() {
        assert!(Config::default().images);
        let mut old: Config = serde_json::from_str("{}").unwrap();
        assert!(old.images);
        old.images = false;
        let restored: Config = serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(!restored.images);
    }

    #[test]
    fn meeting_round_trip_preserves_project_speakers_and_timing() {
        let mut note = Note::new(" 课程 ", " 语文 ");
        note.names.insert("1".into(), "老师".into());
        note.lines.push(Line {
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
