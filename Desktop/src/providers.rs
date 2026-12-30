use crate::model::*;
use anyhow::{ensure, Context, Result};
use serde_json::Value;

pub fn compatible(p: &Value) -> bool {
    matches!(
        p.as_str(),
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
                | "xai"
        )
    )
}

// Older Swift channels may still reference an account scoped by role, service
// and endpoint. Don't carry those secrets over to a changed endpoint.
pub(crate) fn channel_key<'a>(
    store: &'a Value,
    channel: &Value,
    slot: &str,
    reference: &str,
) -> &'a str {
    use sha2::{Digest, Sha256};
    let value = |k: &str| store["values"][k].as_str();
    let primary = format!("{reference}.apiKey");
    if let Some(v) = value(&primary) {
        return v;
    }
    if store["removedAccounts"]
        .as_array()
        .is_some_and(|a| a.iter().any(|s| s == &primary))
    {
        return "";
    }
    let role = match slot {
        "slow" | "chat" => "liveSummaryLLM",
        s => s,
    };
    let provider = channel["providerID"].as_str().unwrap_or_default();
    let base = channel["baseURL"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .trim_matches('/')
        .to_lowercase();
    let scope = if base.is_empty() {
        "vendor".into()
    } else {
        format!("{:x}", Sha256::digest(base.as_bytes()))[..16].to_owned()
    };
    if let Some(legacy) = channel["legacySecretAccountBase"].as_str() {
        let Some((old_role, _)) = legacy.split_once('.') else {
            return "";
        };
        if (old_role == role
            || (matches!(role, "minutesLLM" | "liveSummaryLLM")
                && matches!(old_role, "minutesLLM" | "liveSummaryLLM")))
            && legacy == format!("{old_role}.{provider}.{scope}")
        {
            if let Some(v) = value(&format!("{legacy}.apiKey")) {
                return v;
            }
        }
    }
    value(&format!("{role}.{provider}.{scope}.apiKey")).unwrap_or_default()
}

pub(crate) fn apply(config: &mut Config, data: &Value, store: &Value) -> Result<()> {
    let channels = data["channels"].as_array().context("未找到服务商")?;
    let roles = data["roleSelections"]
        .as_array()
        .context("未找到默认模型")?;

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
        let key = channel_key(store, channel, slot, reference);
        match (Some(slot), channel["providerID"].as_str()) {
            (Some("batchASR"), Some("volcengine-doubao-asr")) => {
                config.file_key = key.into();
            }
            (Some("liveTranscriber"), Some("volcengine-doubao-realtime")) => {
                config.speech = key.into();
            }
            (Some("minutesLLM" | "liveSummaryLLM" | "chat" | "slow"), Some(p))
                if compatible(&Value::from(p)) =>
            {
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
                    key: "validate".into(),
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
            }
            _ => {}
        }
    }
    if imported_minutes || !routes.is_empty() {
        config.routes = routes;
    }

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
    fn scoped_credentials_are_bound_to_endpoint_and_respect_removal() {
        let channel = json!({"providerID":"volcengine-doubao-realtime","baseURL":""});
        let mut store =
            json!({"values":{"liveTranscriber.volcengine-doubao-realtime.vendor.apiKey":"speech"}});
        let read =
            |c: &Value, k: &Value| channel_key(k, c, "liveTranscriber", "channel.a").to_owned();
        assert!(read(&channel, &store) == "speech");
        let mut changed = channel.clone();
        changed["baseURL"] = json!("https://example.com/");
        assert!(read(&changed, &store).is_empty());
        store["removedAccounts"] = json!(["channel.a.apiKey"]);
        assert!(read(&channel, &store).is_empty());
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

#[derive(Clone, Default, PartialEq, serde::Deserialize, serde::Serialize)]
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
    fn uses_file_key(&self) -> bool {
        !self.file_asr.streaming && !self.file_key.trim().is_empty()
    }
    pub fn can_import(&self) -> bool {
        self.uses_file_key() || !self.speech.trim().is_empty()
    }
    pub fn file_config(mut self) -> Config {
        if self.uses_file_key() {
            self.speech = self.file_key.clone();
        }
        self
    }
}

// Never persist raw error text. Request errors can include prompts, addresses
// or credentials. Only transient transport failures permit a second attempt.
pub(crate) fn report_failure(stage: &'static str, attempt: u8, e: &anyhow::Error) -> bool {
    let msg = e.to_string();
    let status = msg
        .rsplit_once('（')
        .and_then(|(_, s)| s.strip_suffix('）'))
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|s| (400..600).contains(s));
    let (reason, retry) = match status {
        Some(408 | 500 | 502 | 503 | 504 | 529) => ("service_unavailable", true),
        Some(401 | 403) => ("permission", false),
        Some(402) => ("balance", false),
        Some(429) => ("quota", false),
        Some(_) => ("rejected", false),
        None if msg.contains("余额") => ("balance", false),
        None if msg.contains("配额") => ("quota", false),
        None if msg.contains("超时") => ("timeout", true),
        None if msg.contains("连接") || e.is::<std::io::Error>() => ("connection", true),
        None if msg == "模型没有返回内容" || msg == "无法读取模型回复" => {
            ("invalid_response", true)
        }
        None if msg.contains("格式") || msg.contains("当前话题") || msg.contains("结构") => {
            ("schema", false)
        }
        None if msg.contains("限制") => ("limit", false),
        None => ("other", false),
    };
    crate::audio::diagnostics::model_event(stage, attempt, reason, status);
    retry
}
