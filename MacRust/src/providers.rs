use crate::model::*;
use anyhow::{ensure, Context, Result};
use objc2::AnyThread;
use objc2_foundation::{ns_string, NSUserDefaults};
use serde_json::Value;

// Read the selected channels only on explicit import. Never persist keys in the
// bundle, log them, or send an existing key to an unrelated custom endpoint.
pub fn import(config: &mut Config) -> Result<()> {
    let defaults = NSUserDefaults::initWithSuiteName(
        NSUserDefaults::alloc(),
        Some(ns_string!("local.fishmeeting.meeting-companion")),
    )
    .context("无法读取 FishMeeting 设置")?;
    let data = defaults
        .dataForKey(ns_string!("provider-configuration"))
        .context("未找到原版模型配置")?;
    let keys = std::fs::read(
        root()
            .parent()
            .unwrap()
            .join("FishMeeting/Credentials/providers.json"),
    )
    .context("未找到原版服务密钥")?;
    let channels: Value = serde_json::from_slice(&data.to_vec())?;
    let store: Value = serde_json::from_slice(&keys)?;
    apply(config, &channels, &store)?;
    if let Some(live) = defaults
        .dataForKey(ns_string!("fishmeeting.doubao.live.v1"))
        .and_then(|d| serde_json::from_slice(&d.to_vec()).ok())
    {
        config.live_asr = live;
    }
    if let Some(file) = defaults
        .dataForKey(ns_string!("fishmeeting.doubao.file.v1"))
        .and_then(|d| serde_json::from_slice(&d.to_vec()).ok())
    {
        config.file_asr = file;
    }
    crate::speech::import_options(&defaults, &store, &mut config.tts);
    Ok(())
}

fn apply(config: &mut Config, data: &Value, store: &Value) -> Result<()> {
    let channels = data["channels"].as_array().context("未找到服务商")?;
    let roles = data["roleSelections"]
        .as_array()
        .context("未找到默认模型")?;
    let mut imported = false;
    let mut imported_minutes = false;
    let slots = roles
        .iter()
        .map(|r| (r["role"].as_str().unwrap_or_default(), r))
        .chain([
            ("slow", &data["slowSummarySelection"]),
            ("chat", &data["meetingQASelection"]),
        ]);
    let mut routes = std::collections::BTreeMap::new();
    for (slot, role) in slots {
        let Some(channel_id) = role["channelID"].as_str() else {
            continue;
        };
        let Some(channel) = channels.iter().find(|c| c["id"] == channel_id) else {
            continue;
        };
        let Some(reference) = channel["secretReference"].as_str() else {
            continue;
        };
        if reference != format!("channel.{channel_id}") {
            continue;
        }
        let Some(key) = store["values"][format!("{reference}.apiKey")]
            .as_str()
            .filter(|k| !k.trim().is_empty())
        else {
            continue;
        };
        match (Some(slot), channel["providerID"].as_str()) {
            (Some("batchASR"), Some("volcengine-doubao-asr")) => {
                config.file_key = key.into();
                imported = true;
            }
            (Some("liveTranscriber"), Some("volcengine-doubao-realtime")) => {
                config.speech = key.into();
                imported = true;
            }
            (
                Some("minutesLLM" | "liveSummaryLLM" | "chat" | "slow"),
                Some(
                    "deepseek"
                    | "openai"
                    | "openai-compatible"
                    | "custom-openai-compatible"
                    | "volcengine-ark"
                    | "qwen"
                    | "moonshot"
                    | "kimi"
                    | "glm"
                    | "gemini"
                    | "siliconflow"
                    | "openrouter"
                    | "xai",
                ),
            ) => {
                let Some(base) = channel["baseURL"].as_str().filter(|s| !s.trim().is_empty())
                else {
                    continue;
                };
                let Some(model) = role["model"].as_str().filter(|s| !s.trim().is_empty()) else {
                    continue;
                };
                let route = Route {
                    base: base.into(),
                    model: model.into(),
                    key: key.into(),
                };
                let test = Config {
                    base: route.base.clone(),
                    model: route.model.clone(),
                    key: route.key.clone(),
                    ..Default::default()
                };
                if endpoint(&test).is_err() {
                    continue;
                }
                if slot == "minutesLLM" {
                    config.base = route.base;
                    config.model = route.model;
                    config.key = route.key;
                    imported_minutes = true;
                } else {
                    routes.insert(
                        if slot == "liveSummaryLLM" {
                            "fast".into()
                        } else {
                            slot.into()
                        },
                        route,
                    );
                }
                imported = true;
            }
            _ => {}
        }
    }
    if imported_minutes || !routes.is_empty() {
        config.routes = routes;
    }
    ensure!(imported, "未找到已配置的豆包或兼容模型");
    Ok(())
}

// A route can inherit the previous lane's credentials. Keep them when editing
// the path on the same host, but never carry them over to a different origin.
pub fn changed_origin(before: &str, after: &str) -> bool {
    if before.trim() == after.trim() {
        return false;
    }
    let parse = |url: &str| reqwest::Url::parse(url.trim()).ok().map(|url| url.origin());
    !matches!((parse(before),parse(after)),(Some(a),Some(b)) if a==b)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn custom_routes_follow_swift_selections_and_reset_on_reimport() {
        let mut c = Config::default();
        let mut data = json!({"channels":[{"id":"a","providerID":"custom-openai-compatible","secretReference":"channel.a","baseURL":"https://example.org/v1"}],
            "roleSelections":[{"role":"minutesLLM","channelID":"a","model":"final"},{"role":"liveSummaryLLM","channelID":"a","model":"fast"}],
            "slowSummarySelection":{"channelID":"a","model":"slow"},
            "meetingQASelection":{"channelID":"a","model":"chat"}});
        let keys = json!({"values":{"channel.a.apiKey":"test"}});
        apply(&mut c, &data, &keys).unwrap();
        for (slot, model) in [
            ("minutes", "final"),
            ("slow", "slow"),
            ("fast", "fast"),
            ("chat", "chat"),
        ] {
            assert_eq!(c.for_lane(slot).model, model);
        }
        data["meetingQASelection"] = Value::Null;
        apply(&mut c, &data, &keys).unwrap();
        assert_eq!(c.for_lane("chat").model, "slow");
        data["slowSummarySelection"] = Value::Null;
        data["roleSelections"].as_array_mut().unwrap().truncate(1);
        apply(&mut c, &data, &keys).unwrap();
        assert_eq!(c.for_lane("chat").model, "final");
        assert!(changed_origin(
            "https://example.org",
            "https://another.example.org"
        ));
        assert!(changed_origin(
            "https://example.org",
            "https://example.org:8443"
        ));
        assert!(!changed_origin(
            "https://example.org",
            "https://example.org:443/v1"
        ));
        assert_eq!(
            endpoint(&c).unwrap().as_str(),
            "https://example.org/v1/chat/completions"
        );
    }
    #[test]
    fn uses_only_selected_channels() {
        let mut config = Config::default();
        let channels = json!({"channels":[{"id":"v","providerID":"volcengine-doubao-realtime","secretReference":"channel.v"},
          {"id":"d","providerID":"deepseek","secretReference":"channel.d","baseURL":"https://api.deepseek.com/v1"}],
          "roleSelections":[{"role":"liveTranscriber","channelID":"v"},{"role":"minutesLLM","channelID":"d","model":"deepseek-flash"}]});
        apply(
            &mut config,
            &channels,
            &json!({"values":{"channel.v.apiKey":"voice","channel.d.apiKey":"llm"}}),
        )
        .unwrap();
        assert_eq!(config.speech, "voice");
        assert_eq!(config.key, "llm");
        assert_eq!(config.model, "deepseek-flash");
    }
}

#[derive(Clone, Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Route {
    pub model: String,
    pub base: String,
    pub key: String,
}

pub fn endpoint(c: &Config) -> Result<reqwest::Url> {
    ensure!(
        !c.model.trim().is_empty() && !c.key.trim().is_empty(),
        "请在模型与服务中配置模型和密钥"
    );
    let mut addr = reqwest::Url::parse(c.base.trim()).context("模型服务地址无效")?;
    ensure!(
        addr.username().is_empty()
            && addr.password().is_none()
            && addr.host_str().is_some()
            && (addr.scheme() == "https"
                || addr.scheme() == "http"
                    && matches!(addr.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))),
        "服务地址需要 HTTPS，仅本机网关支持 HTTP"
    );
    let path = addr.path().trim_end_matches('/');
    let endpoint = if path.ends_with("/chat/completions") {
        path.to_owned()
    } else {
        format!("{path}/chat/completions")
    };
    addr.set_path(&endpoint);
    Ok(addr)
}
impl Config {
    pub fn route(&self, lane: &str) -> Option<&Route> {
        let slots: &[&str] = match lane {
            "fast" => &["fast"],
            "slow" => &["slow", "fast"],
            "chat" => &["chat", "slow", "fast"],
            _ => &[],
        };
        slots.iter().find_map(|k| self.routes.get(*k))
    }
    pub fn for_lane(&self, lane: &str) -> Config {
        let mut out = self.clone();
        if let Some(route) = self.route(lane) {
            out.model = route.model.clone();
            out.key = route.key.clone();
            out.base = route.base.clone();
        }
        out
    }
    pub fn file_config(mut self) -> Config {
        if !self.file_asr.streaming && !self.file_key.trim().is_empty() {
            self.speech = self.file_key.clone();
        }
        self
    }
}
