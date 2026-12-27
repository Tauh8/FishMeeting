// Recognition runs inside Doubao ASR. Only the selected app's cloud IDs and
// display names are kept here, never feature vectors or voice samples.
use crate::{model::Line, shared};
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

mod cloud;
pub use cloud::{change, Change, Sample, Storage};

pub type Voices = BTreeMap<String, String>;
const LIMIT: usize = 50;

pub fn validate_name(name: &str) -> Result<()> {
    ensure!(
        !name.trim().is_empty()
            && name.trim() == name
            && !matches!(name, "我" | "其他人" | "-1")
            && !name.starts_with("说话人 ")
            && name.parse::<i64>().is_err()
            && uuid::Uuid::parse_str(name).is_err()
            && name.chars().count() <= 40
            && !name.chars().any(char::is_control)
            && !name.contains([':', '：', '\u{2028}', '\u{2029}']),
        "请填写 40 字以内的姓名，不能使用说话人编号、冒号或「我」"
    );
    Ok(())
}

pub(crate) fn index(key: &str) -> PathBuf {
    // Explicitly scoped to a speech credential. A shared invitation or a
    // separate AUC key must never receive IDs registered with another key.
    let scope = Sha256::digest(key.trim().as_bytes());
    shared::support().join(format!("Voiceprints/volc-{scope:x}.json"))
}

pub fn load(key: &str) -> Result<Voices> {
    if key.trim().is_empty() {
        return Ok(Voices::new());
    }
    let Some(bytes) = shared::read_file(&index(key))? else {
        return Ok(Voices::new());
    };
    let data: Voices = serde_json::from_slice(&bytes)?;
    ensure!(data.len() <= LIMIT, "声纹库已超过 50 人");
    let mut unique = BTreeSet::new();
    for (name, id) in &data {
        validate_name(name)?;
        ensure!(
            uuid::Uuid::parse_str(id).is_ok() && unique.insert(id),
            "声纹 ID 有误或重复"
        );
    }
    Ok(data)
}

// Retired local models used incompatible embeddings. Offer just the names
// as suggestions, leaving both original stores untouched.
pub fn legacy_names() -> Vec<String> {
    let mut names = BTreeSet::new();
    for path in [
        shared::support().join("Voiceprints/redimnet2-plus-v1.json"),
        crate::model::root().join("voices.json"),
    ] {
        if let Ok(Some(bytes)) = shared::read_file(&path) {
            if let Ok(v) = serde_json::from_slice::<BTreeMap<String, serde::de::IgnoredAny>>(&bytes)
            {
                names.extend(v.into_keys().filter(|n| validate_name(n).is_ok()));
            }
        }
    }
    names.into_iter().collect()
}

pub fn interval(l: &Line) -> (f64, f64) {
    let length = (l.end - l.start).min(30.);
    (l.start + (l.end - l.start - length) / 2., length)
}

pub fn configure(request: &mut Value, voices: &Voices, live: bool) {
    if voices.is_empty() || request["enable_speaker_info"] != true {
        return;
    }
    request["voiceprints"] = Value::Array(voices.values().map(|id| json!({"id":id})).collect());
    if live {
        request["ssd_mode"] = json!(2);
    } else if request["ssd_version"].is_null() {
        request["ssd_version"] = json!("300");
    }
}

#[derive(Default, Copy, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Counts {
    created: u64,
    matched_by_voice: u64,
    reused_on_socket: u64,
    uncertain: u64,
}

#[derive(Default)]
pub(crate) struct Channel {
    pub counts: Counts,
    mapping: BTreeMap<String, String>,
    resumed: Option<bool>,
    unconfirmed: BTreeSet<String>,
}

#[derive(Default)]
pub(crate) struct LiveSpeakers {
    pub voices: Voices,
    next: usize,
}

impl LiveSpeakers {
    pub fn new(voices: Voices) -> Self {
        Self { voices, next: 0 }
    }

    pub fn assign(&mut self, raw: &str, channel: &mut Channel) -> String {
        // Only a requested name/ID can cross a socket boundary. Anonymous
        // numbers are local to one socket and may be reassigned on reconnect.
        if let Some((name, _)) = self
            .voices
            .iter()
            .find(|(name, id)| raw == **name || raw.eq_ignore_ascii_case(id))
        {
            channel.counts.matched_by_voice += 1;
            return name.clone();
        }
        if let Some(value) = channel.mapping.get(raw) {
            channel.counts.reused_on_socket += 1;
            return value.clone();
        }
        // A single replayed turn on a new connection must not create a new
        // person. Repeated IDs on that connection can be numbered again.
        if raw.is_empty()
            || raw == "-1"
            || (*channel.resumed.get_or_insert(self.next > 0)
                && channel.unconfirmed.insert(raw.to_owned()))
        {
            channel.counts.uncertain += 1;
            return "其他人".into();
        }
        self.next += 1;
        channel.counts.created += 1;
        let label = format!("说话人 {}", self.next);
        channel.mapping.insert(raw.to_owned(), label.clone());
        label
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cloud_identity_survives_reconnect_but_socket_numbers_do_not() {
        let id = crate::model::id();
        let mut live = LiveSpeakers {
            voices: Voices::from([("小林".into(), id.clone())]),
            ..Default::default()
        };
        let mut ch = Channel::default();
        assert_eq!(live.assign("0", &mut ch), "说话人 1");
        assert_eq!(live.assign("0", &mut ch), "说话人 1");
        assert_eq!(live.assign("小林", &mut ch), "小林");
        assert_eq!(live.assign("任意未登记名称", &mut ch), "说话人 2");
        for _ in 0..42 {
            let mut ch = Channel::default();
            assert_eq!(live.assign("0", &mut ch), "其他人");
            assert_eq!(live.assign(&id, &mut ch), "小林");
            assert_eq!(live.assign("小林", &mut ch), "小林");
        }
        assert_eq!(live.next, 2);
        let mut resumed = Channel::default();
        assert_eq!(live.assign("0", &mut resumed), "其他人");
        assert_eq!(live.assign("0", &mut resumed), "说话人 3");
        assert_eq!(live.assign("0", &mut resumed), "说话人 3");
    }
    #[test]
    fn requests_respect_diarization_and_the_selected_account() {
        let voices = Voices::from([("小林".into(), crate::model::id())]);
        let mut r = json!({"enable_speaker_info":false});
        configure(&mut r, &voices, true);
        assert!(r.get("voiceprints").is_none());
        r["enable_speaker_info"] = json!(true);
        configure(&mut r, &Voices::default(), true);
        assert!(r.get("voiceprints").is_none());
        configure(&mut r, &voices, true);
        assert_eq!(r["ssd_mode"], 2);
        assert_eq!(r["voiceprints"][0]["id"], voices["小林"]);
        assert!(!r.to_string().contains("小林"));
        for mode in ["200", "300", ""] {
            let mut f = json!({"enable_speaker_info":true});
            if !mode.is_empty() {
                f["ssd_version"] = json!(mode);
            }
            configure(&mut f, &voices, false);
            assert_eq!(f["ssd_version"], if mode == "200" { "200" } else { "300" });
            assert_eq!(f["voiceprints"], r["voiceprints"]);
            assert!(f.get("ssd_mode").is_none());
        }
        assert_ne!(index("k1"), index("k2"));
        assert_eq!(index(" k1"), index("k1"));
    }
}
