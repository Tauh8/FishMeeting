use super::*;
#[path = "connections.rs"]
mod connections;
pub use crate::platform::preferences::suite;
use crate::platform::preferences::{self, object, put, Store};
use crate::providers::{self, Route};
pub use connections::Connection;
const CHANNELS: &str = "provider-configuration";
const LIVE: &str = "fishmeeting.doubao.live.v1";
const FILE: &str = "fishmeeting.doubao.file.v1";
const VOICE: &str = "fishmeeting.doubao.voice.v1";
const TTS: &str = "doubao.tts.v3.apiKey";
fn overlay(raw: &mut Value, patch: Value) {
    if let (Some(dst), Some(src)) = (raw.as_object_mut(), patch.as_object()) {
        for (k, v) in src {
            overlay(dst.entry(k).or_insert(Value::Null), v.clone())
        }
    } else {
        *raw = patch
    }
}
fn secret(store: &mut Value, account: &str, key: &str) {
    if key.is_empty() {
        if let Some(values) = store["values"].as_object_mut() {
            values.remove(account);
        }
        if store["removedAccounts"].is_null() {
            store["removedAccounts"] = json!([]);
        }
        if let Some(a) = store["removedAccounts"].as_array_mut() {
            if !a.iter().any(|x| x == account) {
                a.push(json!(account));
            }
        }
    } else {
        store["values"][account] = json!(key);
        if let Some(a) = store["removedAccounts"].as_array_mut() {
            a.retain(|x| x != account)
        }
    }
}
fn new_channels() -> Value {
    json!({"version":2,"channels":[],"roleSelections":[],"storage":{"tosBucket":"","tosRegion":"","secretAccountBase":"batchASR.volcengine-doubao-asr","tosSecretEndpointSource":""}})
}

#[derive(Clone, PartialEq)]
pub struct Document {
    channels: Value,
    store: Value,
    live: Value,
    file: Value,
    voice: Value,
    voice_id: Option<String>,
    speed: f64,
}
impl Document {
    pub fn read(d: &Store, path: &Path, c: &mut Config) -> Result<Self> {
        let mut channels = object(d, CHANNELS)?;
        if channels.is_null() {
            channels = new_channels()
        }
        ensure!(
            channels["version"] == 2,
            "模型配置版本暂不支持，原设置已保留"
        );
        let store: Value = match read_file(path)? {
            Some(v) => serde_json::from_slice(&v)?,
            None => json!({"values":{}}),
        };
        ensure!(store["values"].is_object(), "模型密钥文件格式异常");
        providers::apply(c, &channels, &store)?;
        let live = object(d, LIVE)?;
        let file = object(d, FILE)?;
        let voice = object(d, VOICE)?;
        if !live.is_null() {
            c.live_asr = serde_json::from_value(live.clone())?;
        }
        if !file.is_null() {
            c.file_asr = serde_json::from_value(file.clone())?;
        }
        let (voice_id, speed) = preferences::voice(d);
        crate::speech::import_options(&voice, voice_id.as_deref(), speed, &store, &mut c.tts);
        Ok(Self {
            channels,
            store,
            live,
            file,
            voice,
            voice_id,
            speed,
        })
    }
    pub fn inherit(&self, c: &mut Config, old: &Config) {
        if c.speech.is_empty() {
            c.speech.clone_from(&old.speech)
        }
        if c.file_key.is_empty() {
            c.file_key.clone_from(&old.file_key)
        }
        if c.key.is_empty() && (!old.key.is_empty() || self.selection("minutesLLM").is_null()) {
            c.key.clone_from(&old.key);
            c.base.clone_from(&old.base);
            c.model.clone_from(&old.model);
        }
        for (slot, route) in &old.routes {
            if !route.key.is_empty() {
                c.routes
                    .entry(slot.clone())
                    .or_insert_with(|| route.clone());
            }
        }
        if self.live.is_null() {
            c.live_asr = old.live_asr.clone()
        }
        if self.file.is_null() {
            c.file_asr = old.file_asr.clone()
        }
        if c.tts.key.is_empty() {
            c.tts.key.clone_from(&old.tts.key)
        }
        if self.voice.is_null() {
            c.tts.sample_rate = old.tts.sample_rate;
            c.tts.language.clone_from(&old.tts.language);
            c.tts.volume = old.tts.volume;
            c.tts.pitch = old.tts.pitch;
            c.tts.quality_first = old.tts.quality_first;
        }
        if self.voice_id.is_none() {
            c.tts.voice.clone_from(&old.tts.voice)
        }
        if self.speed == 0. {
            c.tts.speed = old.tts.speed
        }
    }
    fn selection(&self, slot: &str) -> Value {
        match slot {
            "slow" => self.channels["slowSummarySelection"].clone(),
            "chat" => self.channels["meetingQASelection"].clone(),
            _ => self.channels["roleSelections"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["role"] == slot)
                .cloned()
                .unwrap_or_default(),
        }
    }
    fn set_selection(&mut self, slot: &str, s: Value) {
        if let Some(name) = match slot {
            "slow" => Some("slowSummarySelection"),
            "chat" => Some("meetingQASelection"),
            _ => None,
        } {
            if s.is_null() {
                self.channels.as_object_mut().unwrap().remove(name);
            } else {
                self.channels[name] = s
            }
        } else {
            let a = self.channels["roleSelections"].as_array_mut().unwrap();
            a.retain(|r| r["role"] != slot);
            if !s.is_null() {
                a.push(s)
            }
        }
    }
    fn bind(&mut self, slot: &str, route: &Route) {
        let mut sel = self.selection(slot);
        let role = match slot {
            "slow" | "chat" => "liveSummaryLLM",
            r => r,
        };
        let (provider, name, roles) = match slot {
            "liveTranscriber" => (
                "volcengine-doubao-realtime",
                "豆包实时转写 2.0",
                json!([role]),
            ),
            "batchASR" => (
                "volcengine-doubao-asr",
                "豆包录音文件识别 2.0",
                json!([role]),
            ),
            _ => {
                let roles = json!(["minutesLLM", "liveSummaryLLM"]);
                if !providers::changed_origin(&route.base, "https://api.deepseek.com") {
                    ("deepseek", "DeepSeek", roles)
                } else {
                    ("custom-openai-compatible", "自定义服务", roles)
                }
            }
        };
        let shared = [
            "minutesLLM",
            "liveSummaryLLM",
            "slow",
            "chat",
            "batchASR",
            "liveTranscriber",
        ]
        .iter()
        .any(|&s| {
            s != slot && !sel.is_null() && self.selection(s)["channelID"] == sel["channelID"]
        });
        let channels = self.channels["channels"].as_array_mut().unwrap();
        let usable = |v: &&Value| {
            let Some(id) = v["id"].as_str() else {
                return false;
            };
            if v["secretReference"] != format!("channel.{id}") {
                return false;
            }
            if route.base.is_empty() {
                v["providerID"] == provider
            } else {
                v["baseURL"] == route.base
                    && providers::compatible(&v["providerID"])
                    && v["supportedRoles"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|r| r == role))
            }
        };
        // Switching accounts at one endpoint must select the matching connection
        // before considering a key change on the currently selected connection.
        let existing = channels
            .iter()
            .enumerate()
            .filter(|(_, v)| usable(v))
            .filter_map(|(i, v)| {
                let reference = v["secretReference"].as_str()?;
                let current = v["id"] == sel["channelID"];
                let matches = !route.key.is_empty()
                    && providers::channel_key(&self.store, v, slot, reference) == route.key;
                (matches || (current && !shared)).then_some((!matches, !current, i))
            })
            .min()
            .map(|(_, _, i)| i);
        let index=existing.unwrap_or_else(||{
            let id=crate::model::id();
            channels.push(json!({"id":id,"name":name,"providerID":provider,"baseURL":route.base,"appID":"","secretReference":format!("channel.{id}"),"availableModels":[route.model],"supportedRoles":roles}));
            channels.len()-1
        });
        let ch = &mut channels[index];
        let id = ch["id"].as_str().unwrap().to_string();
        if let Some(a) = ch["availableModels"].as_array_mut() {
            if !a.is_empty() && !a.iter().any(|m| m == &route.model) {
                a.push(json!(route.model))
            }
        }
        if sel["channelID"] != id {
            sel = json!({"role":role,"channelID":id,"thinkingEnabled":false})
        }
        if !route.base.is_empty() || sel["model"].is_null() {
            sel["model"] = json!(route.model);
        }
        secret(&mut self.store, &format!("channel.{id}.apiKey"), &route.key);
        self.set_selection(slot, sel)
    }
    fn patch(&mut self, old: &Config, c: &Config) -> Result<()> {
        for (slot, a, b, model) in [
            (
                "liveTranscriber",
                &old.speech,
                &c.speech,
                "seed-asr-realtime-2.0",
            ),
            (
                "batchASR",
                &old.file_key,
                &c.file_key,
                "录音文件识别 2.0（volc.bigasr.auc）",
            ),
        ] {
            if a != b {
                self.bind(
                    slot,
                    &Route {
                        key: b.clone(),
                        model: model.into(),
                        ..Default::default()
                    },
                )
            }
        }
        let main = |a: &Config| Route {
            base: a.base.clone(),
            key: a.key.clone(),
            model: a.model.clone(),
        };
        if main(old) != main(c) {
            self.bind("minutesLLM", &main(c))
        }
        for (lane, slot) in [
            ("fast", "liveSummaryLLM"),
            ("slow", "slow"),
            ("chat", "chat"),
        ] {
            if old.routes.get(lane) == c.routes.get(lane) {
                continue;
            }
            if let Some(r) = c.routes.get(lane) {
                self.bind(slot, r)
            } else {
                self.set_selection(slot, Value::Null)
            }
        }
        let (a, b) = (serde_json::to_value(old)?, serde_json::to_value(c)?);
        if a["live_asr"] != b["live_asr"] {
            overlay(&mut self.live, b["live_asr"].clone())
        }
        if a["file_asr"] != b["file_asr"] {
            overlay(&mut self.file, b["file_asr"].clone())
        }
        if old.tts.key != c.tts.key {
            secret(&mut self.store, TTS, &c.tts.key)
        }
        if old.tts.voice != c.tts.voice {
            self.voice_id = Some(c.tts.voice.clone())
        }
        if old.tts.speed != c.tts.speed {
            self.speed = c.tts.speed
        }
        let options = |mut v: Value| {
            for k in ["key", "voice", "speed"] {
                v.as_object_mut().unwrap().remove(k);
            }
            v
        };
        let opts = options(b["tts"].clone());
        if options(a["tts"].clone()) != opts {
            overlay(&mut self.voice, opts)
        }
        Ok(())
    }
    pub fn save(&mut self, d: &Store, path: &Path, old: &Config, c: &Config) -> Result<()> {
        let mut next = self.clone();
        next.patch(old, c)?;
        self.persist(d, path, next, c)
    }
    fn persist(&mut self, d: &Store, path: &Path, next: Self, c: &Config) -> Result<()> {
        if next == *self {
            return Ok(());
        }
        let current = Self::read(d, path, &mut Config::default())?;
        ensure!(current == *self, "模型设置已在其他窗口修改，请重新打开应用");
        if next.store != self.store {
            write(path, &next.store)?;
        }
        for (key, a, b) in [
            (CHANNELS, &self.channels, &next.channels),
            (LIVE, &self.live, &next.live),
            (FILE, &self.file, &next.file),
            (VOICE, &self.voice, &next.voice),
        ] {
            if a != b {
                put(d, key, b)?
            }
        }
        preferences::finish(
            d,
            (next.voice_id != self.voice_id).then_some(c.tts.voice.as_str()),
            (next.speed != self.speed).then_some(c.tts.speed),
        )?;
        *self = next;
        Ok(())
    }
}
