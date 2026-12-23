use super::*;

/// A saved channel and its available model IDs. Keep secrets out of the
/// settings JSON, invitation profiles, UI labels and diagnostic strings.
#[derive(Clone, Default)]
pub struct Connection {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub base: String,
    pub key: String,
    pub models: Vec<String>,
    pub assigned: Vec<String>,
}
impl Connection {
    pub fn route(&self, model: &str) -> Route {
        Route {
            model: model.into(),
            key: self.key.clone(),
            base: self.base.clone(),
        }
    }
    pub fn add(&mut self, name: &str) {
        let value = name.trim();
        if !value.is_empty() && !self.models.iter().any(|m| m == value) {
            self.models.push(value.into());
        }
    }
}
impl Document {
    fn connection_list(&self) -> Vec<Connection> {
        let mut result = Vec::new();
        for channel in self.channels["channels"].as_array().into_iter().flatten() {
            if !providers::compatible(&channel["providerID"]) {
                continue;
            }
            let Some(id) = channel["id"].as_str() else {
                continue;
            };
            let reference = format!("channel.{id}");
            if channel["secretReference"] != reference {
                continue;
            }
            let mut item = Connection {
                id: id.to_owned(),
                name: channel["name"].as_str().unwrap_or("自定义服务").to_owned(),
                vendor: channel["providerID"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                base: channel["baseURL"].as_str().unwrap_or_default().to_owned(),
                ..Default::default()
            };
            for model in channel["availableModels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                item.add(model)
            }
            for slot in ["minutesLLM", "liveSummaryLLM", "slow", "chat"] {
                let selected = self.selection(slot);
                if selected["channelID"] == id {
                    item.assigned.push(slot.into());
                    if let Some(m) = selected["model"].as_str() {
                        item.add(m)
                    }
                }
            }
            item.key = providers::channel_key(
                &self.store,
                channel,
                item.assigned
                    .first()
                    .map(String::as_str)
                    .unwrap_or("minutesLLM"),
                &reference,
            )
            .into();
            result.push(item);
        }
        result
    }
    fn update_connection(&mut self, item: &Connection, delete: bool) -> Result<()> {
        let existing = self.connection_list();
        let old = existing.iter().find(|c| c.id == item.id);
        ensure!(
            item.id.is_empty() || old.is_some(),
            "找不到原服务商，请重新打开设置"
        );
        if delete {
            let old = old.context("找不到该服务商")?;
            ensure!(old.assigned.is_empty(), "请先为正在使用的任务切换模型");
            self.channels["channels"]
                .as_array_mut()
                .unwrap()
                .retain(|v| v["id"] != item.id);
            secret(&mut self.store, &format!("channel.{}.apiKey", item.id), "");
            return Ok(());
        }
        ensure!(!item.name.trim().is_empty(), "请输入服务商名称");
        ensure!(
            providers::compatible(&json!(item.vendor)),
            "请选择兼容的服务商"
        );
        ensure!(!item.key.trim().is_empty(), "请输入 API Key");
        let model = item
            .models
            .first()
            .context("请获取模型列表或手动添加一个模型")?;
        let _ = providers::endpoint(&Config {
            base: item.base.clone(),
            key: item.key.clone(),
            model: model.clone(),
            ..Default::default()
        })?;
        if let Some(old) = old {
            ensure!(
                !providers::changed_origin(&old.base, &item.base) || old.key != item.key,
                "服务地址已变更，请重新输入密钥"
            );
            for slot in &old.assigned {
                if let Some(m) = self.selection(slot)["model"].as_str() {
                    ensure!(
                        item.models.iter().any(|name| name == m),
                        "无法移除使用中的模型 {m}"
                    );
                }
            }
        }
        ensure!(
            !existing.iter().any(|c| c.id != item.id
                && c.base.trim_end_matches('/') == item.base.trim_end_matches('/')
                && c.key == item.key),
            "该连接已存在，请编辑已有服务商"
        );
        let id = if item.id.is_empty() {
            crate::model::id()
        } else {
            item.id.clone()
        };
        let list = self.channels["channels"].as_array_mut().unwrap();
        let entry = if let Some(pos) = list.iter().position(|c| c["id"] == id) {
            &mut list[pos]
        } else {
            list.push(json!({"id":id,"secretReference":format!("channel.{id}"),"appID":"","supportedRoles":["minutesLLM","liveSummaryLLM"]}));
            list.last_mut().unwrap()
        };
        entry["name"] = json!(item.name.trim());
        entry["providerID"] = json!(item.vendor);
        entry["baseURL"] = json!(item.base.trim());
        entry["availableModels"] = json!(item.models);
        secret(
            &mut self.store,
            &format!("channel.{id}.apiKey"),
            item.key.trim(),
        );
        Ok(())
    }
}

impl Preferences {
    pub fn connections(&self) -> Vec<Connection> {
        self.state
            .as_ref()
            .map(|(_, doc)| doc.connection_list())
            .unwrap_or_default()
    }
    pub fn save_connection(
        &mut self,
        c: &mut Config,
        item: &Connection,
        delete: bool,
    ) -> Result<()> {
        // Flush pending lane choices before resolving which channels are in use.
        self.save(c)?;
        let (paths, doc) = self.state.as_mut().context("设置尚未载入")?;
        let mut next = doc.clone();
        next.update_connection(item, delete)?;
        let mut updated = c.clone();
        providers::apply(&mut updated, &next.channels, &next.store)?;
        let d = suite(&paths.domain)?;
        doc.persist(&d, &paths.keys(), next, &updated)?;
        self.baseline = updated.clone();
        *c = updated;
        Ok(())
    }
}
