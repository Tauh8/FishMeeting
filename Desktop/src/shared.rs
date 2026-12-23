// Swift and Rust use the same files and preferences domain on this Mac.
// Only Rust-specific UI settings belong in settings.json after the first launch.
use crate::model::{atomic_file, root, write, Config};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[path = "shared/dictionary.rs"]
pub(crate) mod dictionary;
#[path = "shared/models.rs"]
mod models;
pub use models::Connection;

pub fn support() -> PathBuf {
    #[cfg(test)]
    {
        root().join("support")
    }
    #[cfg(not(test))]
    {
        crate::platform::support()
    }
}
pub fn read_file(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(m.is_file(), "设置路径无效");
            Ok(Some(fs::read(path)?))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
struct Paths {
    rust: PathBuf,
    home: PathBuf,
    support: PathBuf,
    domain: String,
}
impl Paths {
    fn current() -> Self {
        #[cfg(test)]
        let domain = format!("local.fishmeeting.test.{}", std::process::id());
        #[cfg(not(test))]
        let domain = "local.fishmeeting.meeting-companion".into();
        Self {
            rust: root(),
            home: crate::library::directory().parent().unwrap().into(),
            support: support(),
            domain,
        }
    }
    fn keys(&self) -> PathBuf {
        self.support.join("Credentials/providers.json")
    }
    fn settings(&self) -> PathBuf {
        self.rust.join("settings.json")
    }
}
fn private(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        for k in [
            "words", "ignored", "speech", "file_key", "tts", "live_asr", "file_asr", "model",
            "base", "key", "routes",
        ] {
            o.remove(k);
        }
        o.insert("sharedVersion".into(), json!(1));
        o.insert("personalPreferencesImported".into(), json!(true));
    }
    v
}
#[derive(Default)]
pub struct Legacy {
    pub names: Vec<String>,
    pub projects: Vec<String>,
    pub enabled: Option<bool>,
    pub style: Option<String>,
    pub language: Option<String>,
}
impl Legacy {
    fn fill(self, c: &mut Config) {
        if c.names.trim().is_empty() {
            let mut names = Vec::new();
            for name in self.names {
                let name = name.trim().to_string();
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
            c.names = names.join("，");
            if !c.alerts_off && self.enabled == Some(false) {
                c.alerts_off = true;
            }
            if self.style.as_deref() == Some("strong") {
                c.strong_alert = true;
            }
        }
        for project in self.projects {
            let name = project.trim();
            if !name.is_empty() && !c.projects.iter().any(|p| p.eq_ignore_ascii_case(name)) {
                c.projects.push(name.to_owned());
            }
        }
        if c.summary_language == 0 {
            c.summary_language = match self.language.as_deref() {
                Some("zh") => 1,
                Some("en") => 2,
                _ => 0,
            };
        }
    }
}

#[derive(Default)]
pub struct Preferences {
    state: Option<(Paths, models::Document)>,
    baseline: Config,
}
impl Preferences {
    pub fn open() -> (Self, Config, String) {
        if std::env::args_os()
            .nth(1)
            .is_some_and(|v| v == "--self-test")
        {
            return (Self::default(), Config::default(), String::new());
        }
        match Self::load(Paths::current()) {
            Ok(v) => v,
            Err(e) => (
                Self::default(),
                Config::default(),
                format!("未能载入共享设置，原文件已保留。{e}"),
            ),
        }
    }
    fn load(paths: Paths) -> Result<(Self, Config, String)> {
        let raw = read_file(&paths.settings())?;
        let v: Value = match raw.as_ref() {
            Some(b) => serde_json::from_slice(b)?,
            None => json!({}),
        };
        ensure!(v.is_object(), "本地设置格式错误");
        ensure!(
            v["sharedVersion"].is_null() || v["sharedVersion"] == 1,
            "请使用新版 FishMeeting"
        );
        let first = v["sharedVersion"].is_null();
        let import_personal = v["personalPreferencesImported"] != true;
        let mut c: Config = serde_json::from_value(private(v.clone()))?;
        // Older installations predate the welcome screen. A fresh settings file
        // explicitly stores false, even if prepared before the first UI launch.
        if raw.is_some() && v.get("setup_seen").is_none() {
            c.setup_seen = true;
        }
        let d = models::suite(&paths.domain)?;
        let doc = models::Document::read(&d, &paths.keys(), &mut c)?;
        dictionary::read(&paths.home, &mut c)?;
        let mut status = String::new();
        let mut prefs = Self {
            baseline: c.clone(),
            state: None,
        };
        if first {
            if let Some(b) = raw.as_ref() {
                let old: Config = serde_json::from_value(v)?;
                doc.inherit(&mut c, &old);
                dictionary::merge(&mut c, &old);
                let backup = paths.rust.join("settings.before-shared.json");
                if !backup.try_exists()? {
                    atomic_file(&backup, |w| Ok(w.write_all(b)?))?
                }
            }
            let n = crate::voice::merge_legacy(
                &paths.rust.join("voices.json"),
                &paths.support.join("Voiceprints/redimnet2-plus-v1.json"),
            )?;
            if n > 0 {
                status = format!("已单独保留 {n} 组同名声纹，请在声纹库确认")
            }
        }
        if import_personal {
            crate::platform::preferences::legacy(&d).fill(&mut c);
        }
        prefs.state = Some((paths, doc));
        if first || import_personal {
            prefs.save(&c)?;
        }
        Ok((prefs, c, status))
    }
    pub fn save(&mut self, c: &Config) -> Result<()> {
        let (paths, doc) = self
            .state
            .as_mut()
            .context("共享设置暂不可用，未覆盖原文件")?;
        let d = models::suite(&paths.domain)?;
        doc.save(&d, &paths.keys(), &self.baseline, c)?;
        dictionary::save(&paths.home, &self.baseline, c)?;
        write(&paths.settings(), &private(serde_json::to_value(c)?))?;
        self.baseline = c.clone();
        Ok(())
    }
    pub fn verify() -> Result<()> {
        let (_, a, _) = Self::load(Paths::current())?;
        let (_, b, _) = Self::load(Paths::current())?;
        ensure!(
            serde_json::to_value(&a)? == serde_json::to_value(&b)?,
            "复查共享设置失败"
        );
        let voices = crate::voice::load()?.len();
        println!(
            "name_aliases={} created_projects={}",
            crate::reminders::aliases(&b.names).count(),
            b.projects.len()
        );
        println!(
            "live={} file={} minutes={} fast={} chat={} tts={} words={} projects={} voices={}",
            !b.speech.is_empty(),
            !b.clone().file_config().speech.is_empty(),
            !b.key.is_empty(),
            !b.for_lane("fast").key.is_empty(),
            !b.for_lane("chat").key.is_empty(),
            !b.tts.key.is_empty(),
            b.terms("").len(),
            b.words.keys().filter(|s| !s.is_empty()).count(),
            voices
        );
        Ok(())
    }
}

#[cfg(test)]
#[path = "shared/tests.rs"]
mod tests;

pub fn selected_models() -> Result<Config> {
    let paths = Paths::current();
    let mut config = Config::default();
    let d = models::suite(&paths.domain)?;
    models::Document::read(&d, &paths.keys(), &mut config)?;
    Ok(config)
}

#[cfg(test)]
pub(crate) use tests::fresh_settings;
