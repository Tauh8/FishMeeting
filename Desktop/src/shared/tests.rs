use super::*;
use crate::platform::preferences;
use crate::{model::id, providers::Route, voice::Voices};
use sha2::{Digest, Sha256};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

struct Fixture {
    dir: PathBuf,
    domain: String,
}
impl Fixture {
    fn new() -> Self {
        let token = id();
        Self {
            dir: root().join(&token),
            domain: format!("local.fishmeeting.test.{token}"),
        }
    }
    fn paths(&self) -> Paths {
        Paths {
            domain: self.domain.clone(),
            rust: self.dir.join("rust"),
            home: self.dir.join("common"),
            support: self.dir.join("support"),
        }
    }
    fn put(&self, k: &str, v: Value) {
        let d = models::suite(&self.domain).unwrap();
        preferences::put(&d, k, &v).unwrap();
        preferences::finish(&d, None, None).unwrap();
    }
    fn get(&self, k: &str) -> Value {
        let d = models::suite(&self.domain).unwrap();
        preferences::object(&d, k).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        preferences::remove_test_domain(&self.domain);
        let _ = fs::remove_dir_all(&self.dir);
    }
}
#[test]
fn swift_and_rust_read_write_one_provider_document() -> Result<()> {
    let f = Fixture::new();
    let p = f.paths();
    let config = json!({"version":2,"channels":[
        {"id":"a","name":"d","appID":"","providerID":"deepseek","secretReference":"channel.a","baseURL":"https://api.deepseek.com","supportedRoles":["minutesLLM","liveSummaryLLM"],"availableModels":["aa","bb"]},
        {"id":"b","providerID":"volcengine-doubao-realtime","secretReference":"channel.b","baseURL":""},
        {"id":"offline","providerID":"other"}],
        "roleSelections":[{"role":"minutesLLM","model":"aa","channelID":"a","thinkingEnabled":true},{"role":"liveSummaryLLM","model":"bb","channelID":"a"},{"role":"liveTranscriber","channelID":"b","model":"old"}],
        "storage":{"keep":1},"future":[1,2]});
    f.put("provider-configuration", config.clone());
    f.put(
        "fishmeeting.doubao.live.v1",
        json!({"silenceMS":1150,"text":{"speakers":false,"future":true}}),
    );
    write(
        &p.keys(),
        &json!({
            "values":{
                "channel.a.apiKey":"a-key",
                "channel.b.apiKey":"b-key",
                "doubao.tts.v3.apiKey":"voice-key"
            },
            "chat":{"extra":1}
        }),
    )?;
    write(
        &p.settings(),
        &Config {
            key: "old-key".into(),
            file_key: "file-key".into(),
            ..Default::default()
        },
    )?;
    let (mut pref, mut c, _) = Preferences::load(f.paths())?;
    assert!(
        c.key == "a-key"
            && c.for_lane("slow").model == "bb"
            && c.speech == "b-key"
            && c.tts.key == "voice-key"
            && c.file_key == "file-key"
    );
    assert!(c.live_asr.silence_ms == 1150 && !c.live_asr.text.speakers);
    c.key = "new-key".into();
    c.tts.key = "reader-key".into();
    c.tts.pitch = 1;
    c.tts.speed = 1.25;
    c.live_asr.silence_ms = 850;
    c.file_asr.streaming = true;
    c.routes.insert(
        "chat".into(),
        Route {
            key: "qa-key".into(),
            base: "https://example.org/v1".into(),
            model: "qa".into(),
        },
    );
    pref.save(&c)?;
    let channel = f.get("provider-configuration");
    assert!(
        channel["channels"][2] == config["channels"][2]
            && channel["storage"] == config["storage"]
            && channel["future"] == config["future"]
    );
    assert!(f.get("fishmeeting.doubao.live.v1")["text"]["future"] == true);
    assert!(f.get("fishmeeting.doubao.voice.v1").get("key").is_none());
    assert!(
        !channel.to_string().contains("-key")
            && !fs::read_to_string(p.settings())?.contains("-key")
    );
    let (mut pref, mut c, _) = Preferences::load(f.paths())?;
    assert!(
        c.key == "new-key"
            && c.for_lane("fast").key == "a-key"
            && c.for_lane("chat").key == "qa-key"
            && c.file_key == "file-key"
    );
    assert!(
        c.tts.key == "reader-key"
            && c.tts.pitch == 1
            && c.tts.speed == 1.25
            && c.live_asr.silence_ms == 850
            && c.file_asr.streaming
    );
    let mut keys: Value = serde_json::from_slice(&fs::read(p.keys())?)?;
    assert!(keys["chat"]["extra"] == 1);
    keys["values"]["channel.b.apiKey"] = json!("external");
    write(&p.keys(), &keys)?;
    c.speech = "stale".into();
    assert!(pref.save(&c).is_err());
    let (_, c, _) = Preferences::load(f.paths())?;
    assert!(c.speech == "external");
    #[cfg(unix)]
    assert_eq!(fs::metadata(p.keys())?.permissions().mode() & 0o777, 0o600);
    Ok(())
}
#[test]
fn union_scoped_terms_and_voices_once_then_respect_deletions() -> Result<()> {
    let f = Fixture::new();
    let p = f.paths();
    let dir = p
        .home
        .join("项目词典")
        .join(format!("{:x}", Sha256::digest("é/a".as_bytes())));
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("project.txt"), "É/A")?;
    fs::write(dir.join("词典.txt"), "Mac=苹果电脑")?;
    fs::write(p.home.join("词典.txt"), "会议=开会")?;
    write(
        &dir.join("dictionary-harvest-ignored.json"),
        &json!(["旧词"]),
    )?;
    let mut c = Config::default();
    c.words.insert("".into(), "会议=开会,会面\n录制".into());
    c.words.insert("e\u{301}/a".into(), "项目".into());
    write(&p.settings(), &c)?;
    let sample = |i: usize| {
        let mut v = vec![0f32; 192];
        v[i] = 1.;
        v
    };
    let path = p.support.join("Voiceprints/redimnet2-plus-v1.json");
    write(&path, &json!({"甲":[sample(0)],"乙":[sample(2)]}))?;
    write(
        &p.rust.join("voices.json"),
        &json!({"甲":sample(1),"丙":sample(3),"乙":sample(2)}),
    )?;
    let (mut pref, mut c, status) = Preferences::load(f.paths())?;
    assert!(!status.is_empty());
    assert_eq!(
        c.terms("é/a"),
        ["Mac", "苹果电脑", "项目", "会议", "开会", "会面", "录制"]
    );
    assert!(c.ignored["É/A"].contains("旧词") && c.words.len() == 2);
    let mut voices: Voices = serde_json::from_slice(&fs::read(&path)?)?;
    assert_eq!(voices.len(), 4);
    assert!(voices["甲"][0] == sample(0) && voices["甲 (Rust 1)"][0] == sample(1));
    let samples = voices.remove("甲").unwrap();
    voices.insert("改名".into(), samples);
    voices.remove("乙");
    write(&path, &voices)?;
    c.words.insert("".into(), "新词".into());
    c.ignored.clear();
    pref.save(&c)?;
    assert_eq!(fs::read_to_string(p.home.join("词典.txt"))?, "新词");
    let (mut pref, mut c, _) = Preferences::load(f.paths())?;
    assert_eq!(c.terms(""), ["新词"]);
    assert_eq!(voices, serde_json::from_slice::<Voices>(&fs::read(path)?)?);
    fs::write(p.home.join("词典.txt"), "其他编辑")?;
    c.words.clear();
    assert!(pref.save(&c).is_err());
    assert_eq!(fs::read_to_string(p.home.join("词典.txt"))?, "其他编辑");
    Ok(())
}
#[test]
fn damaged_configuration_is_not_replaced() -> Result<()> {
    let f = Fixture::new();
    let path = f.paths().keys();
    write(&path, &json!({"invalid":true}))?;
    let before = fs::read(&path)?;
    assert!(Preferences::load(f.paths()).is_err());
    assert_eq!(fs::read(path)?, before);
    assert!(!f.paths().settings().exists());
    Ok(())
}

#[test]
fn import_personal_preferences_once_preserves_edited_names_and_projects() -> Result<()> {
    let legacy = || Legacy {
        names: vec!["林夏".into(), "小夏".into(), " 小夏 ".into()],
        enabled: Some(false),
        style: Some("strong".into()),
        language: Some("en".into()),
        projects: vec!["Lab".into(), "课程".into()],
    };
    let mut c = Config {
        projects: vec!["lab".into()],
        ..Config::default()
    };
    legacy().fill(&mut c);
    assert!(c.alerts_off && c.strong_alert && c.names == "林夏，小夏");
    assert_eq!(c.projects, ["lab", "课程"]);
    assert_eq!(c.summary_language, 2);
    c.names = "我的设置".into();
    c.alerts_off = false;
    c.strong_alert = false;
    c.summary_language = 1;
    legacy().fill(&mut c);
    assert!(c.names == "我的设置" && !c.alerts_off && !c.strong_alert && c.summary_language == 1);
    let f = Fixture::new();
    let (mut prefs, mut c, _) = Preferences::load(f.paths())?;
    c.names.clear();
    c.projects.clear();
    prefs.save(&c)?;
    let v: Value = serde_json::from_slice(&fs::read(f.paths().settings())?)?;
    assert_eq!(v["personalPreferencesImported"], true);
    assert!(Preferences::load(f.paths())?.1.names.is_empty());
    Ok(())
}

#[test]
fn provider_catalog_keeps_distinct_models_and_shared_assignments() -> Result<()> {
    let f = Fixture::new();
    let (mut pref, mut c, _) = Preferences::load(f.paths())?;
    let mut entry = Connection {
        name: "我的模型".into(),
        base: "https://example.org/v1".into(),
        vendor: "custom-openai-compatible".into(),
        key: "local-only".into(),
        ..Default::default()
    };
    entry.add("first");
    entry.add("second");
    entry.add("first");
    pref.save_connection(&mut c, &entry, false)?;
    assert!(pref.save_connection(&mut c, &entry, false).is_err());
    c.base = entry.base.clone();
    c.key = entry.key.clone();
    c.model = "first".into();
    c.routes.insert("chat".into(), entry.route("second"));
    pref.save(&c)?;
    let mut saved = pref.connections().remove(0);
    assert_eq!(saved.models.len(), 2);
    assert_eq!(saved.assigned.len(), 2);
    assert!(pref.save_connection(&mut c, &saved, true).is_err());
    saved.name = "新名称".into();
    saved.key = "rotated".into();
    pref.save_connection(&mut c, &saved, false)?;
    let (p, reopened, _) = Preferences::load(f.paths())?;
    assert_eq!(p.connections().len(), 1);
    assert_eq!(p.connections()[0].name, "新名称");
    assert!(reopened.key == "rotated" && reopened.for_lane("chat").key == "rotated");
    assert!(!fs::read_to_string(f.paths().settings())?.contains("rotated"));
    assert_eq!(reopened.for_lane("chat").model, "second");
    Ok(())
}

pub(crate) fn fresh_settings() -> impl Fn() -> (Preferences, Config) {
    let fixture = Fixture::new();
    move || {
        let (p, c, _) = Preferences::load(fixture.paths()).unwrap();
        (p, c)
    }
}

#[test]
fn upgrading_a_previous_install_skips_setup() -> Result<()> {
    let f = Fixture::new();
    write(
        &f.paths().settings(),
        &json!({"sharedVersion":1, "personalPreferencesImported":true}),
    )?;
    let (_, c, _) = Preferences::load(f.paths())?;
    assert!(c.setup_seen);
    Ok(())
}

#[test]
fn selecting_another_account_does_not_replace_the_previous_one() -> Result<()> {
    let load = fresh_settings();
    let (mut pref, mut c) = load();
    let mut source = Connection {
        base: "https://example.org/v1".into(),
        vendor: "custom-openai-compatible".into(),
        models: vec!["common".into()],
        ..Default::default()
    };
    for account in ["first", "second"] {
        source.name = account.into();
        source.key = account.into();
        pref.save_connection(&mut c, &source, false)?;
    }
    c.base = source.base;
    c.model = "common".into();
    c.key = "first".into();
    pref.save(&c)?;
    c.key = "second".into();
    pref.save(&c)?;
    let (pref, c) = load();
    assert!(c.key == "second");
    let channels = pref.connections();
    assert_eq!(channels.len(), 2);
    assert!(channels.iter().all(|ch| ch.name == ch.key));
    Ok(())
}
