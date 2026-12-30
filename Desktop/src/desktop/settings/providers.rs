use super::*;
use crate::providers::Route;
use std::{sync::mpsc, time::Duration};

type Lane = (&'static str, &'static str, &'static str, &'static str);
const LANES: [Lane; 4] = [
    ("fast", "即时摘要", "约每 40 秒更新", "bolt"),
    ("slow", "话题整理", "约每 150 秒更新", "text.alignleft"),
    ("minutes", "会后纪要", "提炼结论和待办", "doc.text"),
    (
        "chat",
        "会议助手",
        "问答、点名建议和提醒",
        "bubble.left.and.bubble.right",
    ),
];
const VENDORS: [(&str, &str, &str); 11] = [
    ("deepseek", "DeepSeek", "https://api.deepseek.com/v1"),
    (
        "qwen",
        "阿里百炼",
        "https://dashscope.aliyuncs.com/compatible-mode/v1",
    ),
    ("glm", "智谱 GLM", "https://open.bigmodel.cn/api/paas/v4"),
    (
        "volcengine-ark",
        "火山方舟",
        "https://ark.cn-beijing.volces.com/api/v3",
    ),
    ("openai", "OpenAI", "https://api.openai.com/v1"),
    (
        "gemini",
        "Google Gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai",
    ),
    ("moonshot", "月之暗面 Kimi", "https://api.moonshot.cn/v1"),
    ("siliconflow", "硅基流动", "https://api.siliconflow.cn/v1"),
    ("openrouter", "OpenRouter", "https://openrouter.ai/api/v1"),
    ("xai", "xAI Grok", "https://api.x.ai/v1"),
    ("custom-openai-compatible", "自定义服务", ""),
];
type Preset = (&'static str, &'static str, &'static str);

fn vendor_grid(ui: &mut Ui, selected: Option<&str>, skip: &[Connection]) -> Option<Preset> {
    let mut choice = None;
    let cols = (ui.available_width() / 174.).floor().clamp(2., 4.) as usize;
    let gap = 9.;
    let width = (ui.available_width() - gap * (cols - 1) as f32) / cols as f32;
    let entries = VENDORS
        .into_iter()
        .filter(|(id, ..)| {
            *id == "custom-openai-compatible"
                || !skip
                    .iter()
                    .any(|c| c.vendor == *id || (*id == "moonshot" && c.vendor == "kimi"))
        })
        .collect::<Vec<_>>();
    for row in entries.chunks(cols) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.), egui::Sense::hover());
        for (index, &(id, name, base)) in row.iter().enumerate() {
            let cell = box_at(
                r.left() + (width + gap) * index as f32,
                r.top(),
                width,
                r.height(),
            );
            let hit = target(ui, cell, ("vendor", id));
            let active = Some(id) == selected;
            hit.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, active, name)
            });
            tile(
                ui,
                cell,
                8,
                if active {
                    PALE
                } else if hit.hovered() {
                    SUBTLE
                } else {
                    WHITE
                },
                if active { ACCENT } else { LINE },
            );
            provider_logo(ui, id, cell.left_center() + vec2(25., 0.), 24.);
            clipped(
                ui,
                Rect::from_min_max(cell.min + vec2(47., 0.), cell.max - vec2(6., 0.)),
                name,
                13.,
                active,
                if active { ACCENT } else { INK },
            );
            if hit.clicked() {
                choice = Some((id, name, base));
            }
        }
    }
    choice
}

type Response = Result<Vec<String>, String>;
#[derive(Default)]
pub(super) struct Editor {
    item: Connection,
    new_model: String,
    result: Option<mpsc::Receiver<Response>>,
    message: String,
    confirm: bool,
    query: String,
    switching: bool,
}
impl Editor {
    fn preset(&mut self, (vendor, name, base): (&str, &str, &str)) {
        self.item = Connection {
            vendor: vendor.into(),
            name: name.into(),
            base: base.into(),
            ..Default::default()
        };
        self.message.clear();
        self.new_model.clear();
        self.query.clear();
    }
    fn start(&mut self, ctx: &egui::Context, test: bool) {
        let (send, receive) = mpsc::channel();
        let ctx = ctx.clone();
        let route = self.item.route(
            self.item
                .models
                .first()
                .map(String::as_str)
                .unwrap_or("models"),
        );
        self.message.clear();
        self.result = Some(receive);
        std::thread::spawn(move || {
            let _ = send.send(request(route, test));
            ctx.request_repaint();
        });
    }
    fn poll(&mut self) {
        let Some(r) = &self.result else { return };
        let outcome = match r.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("请求已中断，请重试".into()),
            Ok(v) => v,
        };
        self.result = None;
        self.message = match outcome {
            Err(e) => e,
            Ok(list) if list.is_empty() => "连接正常".to_string(),
            Ok(list) => {
                let n = list.len();
                for m in list {
                    self.item.add(&m);
                }
                format!("已获取 {n} 个模型")
            }
        };
    }
}

fn request(route: Route, test: bool) -> Response {
    use std::io::Read;
    let config = Config {
        base: route.base,
        model: route.model,
        key: route.key,
        ..Default::default()
    };
    let mut url = providers::endpoint(&config).map_err(|e| e.to_string())?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "网络初始化失败")?;
    let req = if test {
        client.post(url).json(&serde_json::json!({"model":config.model,"messages":[{"role":"user","content":"Reply OK"}],"max_tokens":8,"stream":false}))
    } else {
        let path = format!(
            "{}/models",
            url.path().trim_end_matches("/chat/completions")
        );
        url.set_path(&path);
        client.get(url)
    };
    let response = req
        .bearer_auth(config.key.trim())
        .send()
        .map_err(|_| "连接失败，请检查服务地址和网络")?;
    match response.status().as_u16() {
        200..=299 => {}
        401 | 403 => return Err("请检查 API Key 和模型权限".into()),
        402 => return Err("服务商账户余额不足".into()),
        429 => return Err("请求频率或额度超限，请查看服务商用量".into()),
        404 if !test => return Err("服务商未开放模型列表，请手动添加模型 ID".into()),
        n => return Err(format!("服务请求失败（HTTP {n}）")),
    }
    let mut raw = Vec::new();
    response
        .take(4 * 1024 * 1024)
        .read_to_end(&mut raw)
        .map_err(|_| "无法读取服务响应")?;
    let body: serde_json::Value = serde_json::from_slice(&raw).map_err(|_| "服务响应格式异常")?;
    if test {
        if body["choices"].as_array().is_some_and(|l| !l.is_empty()) {
            return Ok(Vec::new());
        }
        return Err("没有收到模型回答，请检查模型 ID".into());
    }
    let mut models = body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["id"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .map(String::from)
        .collect::<Vec<_>>();
    models.sort();
    models.dedup();
    if models.is_empty() {
        return Err("未找到可用模型，请手动添加模型 ID".into());
    }
    Ok(models)
}

fn choose(c: &mut Config, lane: &str, route: Route) {
    if lane == "minutes" {
        c.model = route.model;
        c.base = route.base;
        c.key = route.key;
    } else {
        c.routes.insert(lane.into(), route);
    }
}
fn effective(c: &Config, lane: &str) -> Route {
    c.route(lane).cloned().unwrap_or_else(|| Route {
        base: c.base.clone(),
        key: c.key.clone(),
        model: c.model.clone(),
    })
}

struct Assignment {
    route: Route,
    tasks: Vec<Lane>,
}

fn assignments(c: &Config) -> Vec<Assignment> {
    let mut groups: Vec<Assignment> = Vec::new();
    for task in LANES {
        let route = effective(c, task.0);
        if let Some(group) = groups.iter_mut().find(|g| g.route == route) {
            group.tasks.push(task);
        } else {
            groups.push(Assignment {
                route,
                tasks: vec![task],
            });
        }
    }
    groups
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Scope {
    Group(&'static str),
    Task(&'static str),
}

// Inherited routes form a chain. Pin only the unrelated tasks whose model
// would otherwise change, in fallback order (fast, slow, chat).
fn assign(c: &mut Config, tasks: &[Lane], selected: Option<Route>) {
    let before = LANES.map(|(key, ..)| effective(c, key));
    for &(key, ..) in tasks {
        if let Some(route) = &selected {
            choose(c, key, route.clone());
        } else {
            c.routes.remove(key);
        }
    }
    for ((key, ..), previous) in LANES.into_iter().zip(before) {
        if !tasks.iter().any(|t| t.0 == key) && effective(c, key) != previous {
            choose(c, key, previous);
        }
    }
}

fn apply_all(c: &mut Config, slot: &str) {
    let selected = effective(c, slot);
    assign(c, &LANES, Some(selected));
}

impl Services {
    fn model_button(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        scope: Scope,
        text: &str,
        glyph: &str,
        hint: &str,
    ) {
        let response = target(ui, r, ("model-scope", scope));
        let selected = self.picked == Some(scope);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, hint));
        let hot = response.hovered() || response.has_focus();
        let color = if selected || hot { ACCENT } else { INK };
        tile(
            ui,
            r,
            7,
            if selected {
                PALE
            } else if hot {
                SUBTLE
            } else {
                WHITE
            },
            if selected { ACCENT } else { LINE },
        );
        let mid = r.center();
        if !glyph.is_empty() {
            icon(
                ui,
                mid - vec2(39., 0.),
                glyph,
                15.,
                if selected || hot { ACCENT } else { MUTED },
            );
        }
        center(
            ui,
            mid + vec2(if glyph.is_empty() { -8. } else { 1. }, 0.),
            text,
            13.,
            selected,
            color,
        );
        icon(
            ui,
            mid + vec2(if glyph.is_empty() { 31. } else { 40. }, 0.),
            if selected {
                "chevron.up"
            } else {
                "chevron.down"
            },
            12.,
            MUTED,
        );
        if response.on_hover_text(hint).clicked() {
            self.picked = (!selected).then_some(scope);
            self.filter.clear();
            self.confirm_all = false;
        }
    }
}

impl App {
    pub(in crate::desktop) fn default_models(&mut self, ui: &mut Ui) {
        let sources = self.preferences.connections();
        let empty = sources.is_empty()
            && self.config.key.trim().is_empty()
            && self.config.routes.values().all(|r| r.key.trim().is_empty());
        panel(ui, |ui| {
            if empty {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 82.), egui::Sense::hover());
                if illustrated_action(
                    ui,
                    r,
                    Art::Services,
                    "添加模型服务商",
                    "配置后即可生成纪要、向会议助手提问",
                    false,
                )
                .clicked()
                {
                    self.ui_state.services.reset_editor();
                    self.ui_state.services.pane = Pane::Providers;
                }
                return;
            }
            ui.horizontal_wrapped(|ui| {
                title(ui, "sparkles", "默认模型");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link("管理服务商").clicked() {
                        self.ui_state.services.reset_editor();
                        self.ui_state.services.pane = Pane::Providers;
                    }
                });
            });
            for group in assignments(&self.config) {
                ui.separator();
                self.model_group(ui, &sources, &group);
            }
        });
        panel(ui, |ui| {
            title(ui, "doc.text", "纪要偏好");
            switch(ui, "向纪要模型发送所选窗口的截图", &mut self.config.images);
            ui.add(
                TextEdit::multiline(&mut self.config.template)
                    .hint_text("例如，按课程知识点和例题整理")
                    .desired_width(f32::INFINITY)
                    .desired_rows(2)
                    .margin(9.),
            );
        });
    }
    pub(super) fn invited_models(&self, ui: &mut Ui) {
        for group in assignments(&self.config) {
            ui.separator();
            ui.label(label(&group.route.model, 14., true, INK));
            help(
                ui,
                &group
                    .tasks
                    .iter()
                    .map(|t| t.1)
                    .collect::<Vec<_>>()
                    .join("  ·  "),
            );
        }
    }

    fn model_group(&mut self, ui: &mut Ui, sources: &[Connection], group: &Assignment) {
        let route = &group.route;
        let tasks = &group.tasks;
        let (first, name, hint, glyph) = tasks[0];
        let provider = sources
            .iter()
            .find(|s| s.base == route.base && s.key == route.key);
        let (head, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 42.), egui::Sense::hover());
        let action = box_at(head.right() - 112., head.top() + 4., 112., 34.);
        let mut at = head.left_center();
        let configured = !route.key.is_empty();
        let title = if configured {
            provider_logo(
                ui,
                provider.map_or("", |p| &p.vendor),
                at + vec2(17., 0.),
                30.,
            );
            at.x += 44.;
            format!(
                "{}   /   {}",
                provider.map_or("自定义服务", |p| &p.name),
                route.model
            )
        } else {
            "尚未选择模型".to_owned()
        };
        let desc = Rect::from_min_max(
            pos2(at.x, head.top()),
            pos2(action.left() - 10., head.bottom()),
        );
        clipped(ui, desc, &title, 15., true, INK);
        ui.interact(
            desc,
            ui.id().with(("assignment", first)),
            egui::Sense::hover(),
        )
        .on_hover_text(&title);
        let s = &mut self.ui_state.services;
        if tasks.len() == 1 {
            s.model_button(ui, action, Scope::Task(first), name, glyph, hint);
        } else {
            s.model_button(
                ui,
                action,
                Scope::Group(first),
                if !configured {
                    "选择模型"
                } else if tasks.len() == LANES.len() {
                    "统一更换"
                } else {
                    "更换这组"
                },
                "",
                "同时设置下方用途的模型",
            );
            let (row, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 36.), egui::Sense::hover());
            let step = (row.width() + 8.) / tasks.len() as f32;
            for (i, &(key, name, hint, glyph)) in tasks.iter().enumerate() {
                let r = box_at(
                    row.left() + i as f32 * step,
                    row.top(),
                    step - 8.,
                    row.height(),
                );
                s.model_button(
                    ui,
                    r,
                    Scope::Task(key),
                    name,
                    glyph,
                    &format!("{hint}，单独设置模型"),
                );
            }
        }
        let Some(scope) = s.picked else {
            return;
        };
        let selected = match scope {
            Scope::Group(key) if key == first => tasks.as_slice(),
            Scope::Task(key) => {
                let Some(task) = tasks.iter().find(|t| t.0 == key) else {
                    return;
                };
                std::slice::from_ref(task)
            }
            _ => return,
        };
        ui.push_id(scope, |ui| self.choose_model(ui, sources, selected));
    }

    fn choose_model(&mut self, ui: &mut Ui, sources: &[Connection], tasks: &[Lane]) {
        let lane = tasks[0].0;
        let s = &mut self.ui_state.services;
        ui.add(
            TextEdit::singleline(&mut s.filter)
                .hint_text("搜索服务商或模型")
                .desired_width(f32::INFINITY)
                .margin(8.),
        );
        let filter = s.filter.to_lowercase();
        let active = effective(&self.config, lane);
        let mut picked = None;
        let mut changed = false;
        egui::ScrollArea::vertical()
            .id_salt("models")
            .max_height(177.)
            .show(ui, |ui| {
                let mut matches = 0;
                for source in sources.iter().filter(|s| !s.key.is_empty()) {
                    for name in &source.models {
                        let text = format!("{}    {name}", source.name);
                        if !text.to_lowercase().contains(&filter) {
                            continue;
                        }
                        let current = source.base == active.base
                            && source.key == active.key
                            && name == &active.model;
                        if ui.selectable_label(current, &text).clicked() {
                            picked = Some(source.route(name));
                        }
                        matches += 1;
                    }
                }
                if matches == 0 {
                    help(ui, "还没有匹配的模型，可在服务商中获取列表或手动添加。");
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui.link("添加服务商").clicked() {
                s.pane = Pane::Providers;
                s.picked = None;
            }
            if tasks.len() == 1
                && lane != "minutes"
                && self.config.routes.contains_key(lane)
                && ui.link("跟随默认设置").clicked()
            {
                assign(&mut self.config, tasks, None);
                changed = true;
                s.picked = None;
            }
            if s.confirm_all {
                if ui.link("确认替换全部模型").clicked() {
                    apply_all(&mut self.config, lane);
                    changed = true;
                    s.picked = None;
                }
                if ui.link("取消").clicked() {
                    s.confirm_all = false;
                }
            } else if tasks.len() < LANES.len()
                && !active.key.is_empty()
                && ui.link("应用到所有用途").clicked()
            {
                s.confirm_all = true;
            }
        });
        if let Some(route) = picked {
            assign(&mut self.config, tasks, Some(route));
            s.picked = None;
            changed = true;
        }
        if changed {
            self.save_config(false);
        }
    }

    pub(in crate::desktop) fn providers_panel(&mut self, ui: &mut Ui) {
        let s = &mut self.ui_state.services;
        if let Some(edit) = &mut s.edit {
            let mut exit = false;
            let mut commit = None;
            panel(ui, |ui| {
                edit.poll();
                let idle = edit.result.is_none();
                ui.horizontal(|ui| {
                    if ui.link("‹ 服务商").clicked() {
                        exit = true;
                    }
                    ui.label(label(" / ", 13., false, MUTED));
                    ui.label(label(
                        if edit.item.id.is_empty() {
                            "添加服务商"
                        } else {
                            "编辑服务商"
                        },
                        13.,
                        false,
                        MUTED,
                    ));
                });
                ui.add_space(3.);
                ui.add_enabled_ui(idle, |ui| {
                    ui.horizontal(|ui| {
                        let (logo, _) =
                            ui.allocate_exact_size(vec2(46., 54.), egui::Sense::hover());
                        provider_logo(ui, &edit.item.vendor, logo.center(), 40.);
                        let title = VENDORS
                            .iter()
                            .find(|p| p.0 == edit.item.vendor)
                            .map(|p| p.1)
                            .unwrap_or(&edit.item.name);
                        ui.label(label(title, 18., true, INK));
                        if edit.item.id.is_empty()
                            && ui
                                .link(if edit.switching {
                                    "收起"
                                } else {
                                    "切换服务商"
                                })
                                .clicked()
                        {
                            edit.switching = !edit.switching;
                        }
                    });
                    if edit.switching {
                        if let Some(preset) = vendor_grid(ui, Some(&edit.item.vendor), &[]) {
                            if preset.0 != edit.item.vendor {
                                edit.preset(preset);
                            }
                            edit.switching = false;
                        }
                    }
                    ui.separator();
                    let initial = (
                        edit.item.name.clone(),
                        edit.item.base.clone(),
                        edit.item.key.clone(),
                    );
                    setting(
                        ui,
                        "服务商名称",
                        &mut edit.item.name,
                        false,
                        "例如，工作账号",
                    );
                    address(ui, &mut edit.item.base, &mut edit.item.key);
                    setting(ui, "API Key", &mut edit.item.key, true, "输入服务商密钥");
                    if initial.0 != edit.item.name
                        || initial.1 != edit.item.base
                        || initial.2 != edit.item.key
                    {
                        edit.message.clear();
                    }
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label("可用模型", 14., true, INK));
                        let ready =
                            !edit.item.key.trim().is_empty() && !edit.item.base.trim().is_empty();
                        if ui.add_enabled(ready, Button::new("获取模型列表")).clicked() {
                            edit.start(ui.ctx(), false);
                        }
                        if ui
                            .add_enabled(
                                ready && !edit.item.models.is_empty(),
                                Button::new("测试连接"),
                            )
                            .on_hover_text("向首个模型发送简短测试请求")
                            .clicked()
                        {
                            edit.start(ui.ctx(), true);
                        }
                    });
                    ui.horizontal(|ui| {
                        let field = ui.add(
                            TextEdit::singleline(&mut edit.new_model)
                                .margin(8.)
                                .desired_width(ui.available_width() - 105.)
                                .hint_text("输入模型 ID"),
                        );
                        if ui.button("添加").clicked()
                            || field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            edit.item.add(&edit.new_model);
                            edit.new_model.clear();
                        }
                    });
                    if edit.item.models.len() > 8 || !edit.query.is_empty() {
                        ui.add(
                            TextEdit::singleline(&mut edit.query)
                                .margin(7.)
                                .desired_width(f32::INFINITY)
                                .hint_text("搜索已添加模型"),
                        );
                    }
                    let filter = edit.query.to_lowercase();
                    let mut remove = None;
                    egui::ScrollArea::vertical()
                        .id_salt("manage-models")
                        .max_height(166.)
                        .show(ui, |ui| {
                            for (i, m) in edit.item.models.iter().enumerate() {
                                if !m.to_lowercase().contains(&filter) {
                                    continue;
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if ui.small_button("×").on_hover_text("移除模型").clicked()
                                    {
                                        remove = Some(i);
                                    }
                                    ui.label(m);
                                });
                            }
                        });
                    if let Some(i) = remove {
                        edit.item.models.remove(i);
                        edit.message.clear();
                    }
                });
                if !idle {
                    loading(ui, "正在连接服务商");
                }
                if inline_message(ui, &edit.message, MUTED) {
                    edit.message.clear();
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(idle, accent("保存服务商")).clicked() {
                        commit = Some(false);
                    }
                    if ui.button("取消").clicked() {
                        exit = true;
                    }
                    if !edit.item.id.is_empty()
                        && edit.item.assigned.is_empty()
                        && ui
                            .add_enabled(
                                idle,
                                Button::new(if edit.confirm {
                                    "确认删除"
                                } else {
                                    "删除服务商"
                                }),
                            )
                            .clicked()
                    {
                        if edit.confirm {
                            commit = Some(true);
                        } else {
                            edit.confirm = true;
                        }
                    }
                });
            });
            if let Some(deleting) = commit {
                if !deleting {
                    edit.item.add(&edit.new_model);
                }
                let first = !deleting
                    && self.config.key.is_empty()
                    && self.preferences.connections().is_empty();
                match self
                    .preferences
                    .save_connection(&mut self.config, &edit.item, deleting)
                {
                    Err(e) => edit.message = e.to_string(),
                    Ok(()) => {
                        if first {
                            choose(
                                &mut self.config,
                                "minutes",
                                edit.item.route(&edit.item.models[0]),
                            );
                            if let Err(e) = self.preferences.save(&self.config) {
                                edit.message = e.to_string();
                                return;
                            }
                        }
                        exit = true;
                        s.feedback = if deleting {
                            "已删除服务商"
                        } else {
                            "服务商已保存"
                        }
                        .into();
                    }
                }
            }
            if exit {
                s.edit = None;
            }
            return;
        }
        let sources = self.preferences.connections();
        if !sources.is_empty() {
            panel(ui, |ui| {
                title(ui, "globe", "我的服务商");
                for item in &sources {
                    ui.separator();
                    let (r, _) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 64.), egui::Sense::hover());
                    let hit = target(ui, r, ("provider", &item.id));
                    hit.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            format!("编辑 {}", item.name),
                        )
                    });
                    if hit.hovered() {
                        tile(ui, r, 7, SUBTLE, CLEAR);
                    }
                    let badge = box_at(r.left() + 6., r.top() + 10., 44., 44.);
                    provider_logo(ui, &item.vendor, badge.center(), 34.);
                    let top = box_at(r.left() + 65., r.top() + 6., r.width() - 105., 25.);
                    clipped(ui, top, &item.name, 15., true, INK);
                    let host = reqwest::Url::parse(&item.base)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_owned))
                        .unwrap_or_default();
                    let detail = format!(
                        "{host}    {} 个模型    {}",
                        item.models.len(),
                        if item.key.is_empty() {
                            "待配置"
                        } else {
                            "已配置"
                        }
                    );
                    clipped(ui, top.translate(vec2(0., 25.)), &detail, 12., false, MUTED);
                    icon(
                        ui,
                        r.right_center() - vec2(14., 0.),
                        "chevron.right",
                        16.,
                        MUTED,
                    );
                    if hit.clicked() {
                        s.edit = Some(Editor {
                            item: item.clone(),
                            ..Default::default()
                        });
                        s.feedback.clear();
                    }
                }
            });
        }
        panel(ui, |ui| {
            title(ui, "globe", "添加服务商");
            ui.add_space(2.);
            if let Some(preset) = vendor_grid(ui, None, &sources) {
                let mut editor = Editor::default();
                editor.preset(preset);
                s.edit = Some(editor);
                s.feedback.clear();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_one_inherited_task_keeps_other_assignments() {
        for task in LANES {
            let mut c = Config {
                key: "fixture".into(),
                ..Default::default()
            };
            let before = effective(&c, "minutes");
            let mut new = before.clone();
            new.model = "reasoner".into();
            assert_eq!(assignments(&c).len(), 1);
            assign(&mut c, &[task], Some(new.clone()));
            let groups = assignments(&c);
            assert_eq!(groups.len(), 2);
            let remaining = groups.iter().find(|g| g.route == before).unwrap();
            assert_eq!(remaining.tasks.len(), 3);
            assert!(effective(&c, task.0) == new);
            let mut other = new.clone();
            other.key = "another account".into();
            assign(&mut c, &remaining.tasks, Some(other));
            assert_eq!(assignments(&c).len(), 2);
            assert!(effective(&c, task.0) == new);
            apply_all(&mut c, task.0);
            assert_eq!(assignments(&c).len(), 1);
            assert!(LANES.iter().all(|t| effective(&c, t.0) == new));
        }
    }

    #[test]
    fn reset_only_affects_the_selected_task() {
        let mut c = Config::default();
        choose(
            &mut c,
            "fast",
            Route {
                model: "quick".into(),
                ..Default::default()
            },
        );
        assign(&mut c, &LANES[..1], None);
        assert!(c.route("fast").is_none());
        assert_eq!(effective(&c, "slow").model, "quick");
        assert_eq!(effective(&c, "chat").model, "quick");
    }

    #[test]
    fn change_one_lane_then_apply_to_all() {
        let mut c = Config::default();
        let route = |model: &str| Route {
            model: model.into(),
            base: "https://example.org/v1".into(),
            key: "test".into(),
        };
        for (lane, ..) in LANES {
            choose(&mut c, lane, route(lane));
        }
        choose(&mut c, "chat", route("assistant"));
        assert_eq!(c.model, "minutes");
        assert_eq!(c.for_lane("slow").model, "slow");
        assert_eq!(c.for_lane("fast").model, "fast");
        apply_all(&mut c, "chat");
        for (lane, ..) in LANES {
            assert_eq!(c.for_lane(lane).model, "assistant");
        }
        choose(&mut c, "minutes", route("new"));
        assert_eq!(c.for_lane("fast").model, "assistant");
    }

    #[test]
    fn provider_list_and_connection_probe_use_the_selected_endpoint() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        for (test, path, body) in [
            (
                false,
                "GET /v1/models ",
                r#"{"data":[{"id":"b"},{"id":"a"},{"id":"a"},{"id":""}]}"#,
            ),
            (
                true,
                "POST /v1/chat/completions ",
                r#"{"choices":[{"message":{"content":"OK"}}]}"#,
            ),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!(
                "http://{}/v1/chat/completions",
                listener.local_addr().unwrap()
            );
            let handle = std::thread::spawn(move || {
                let (mut peer, _) = listener.accept().unwrap();
                peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut raw = Vec::new();
                let mut buf = [0u8; 1024];
                loop {
                    let n = peer.read(&mut buf).unwrap();
                    assert!(n > 0);
                    raw.extend_from_slice(&buf[..n]);
                    if raw.windows(4).any(|s| s == b"\r\n\r\n") && (!test || raw.ends_with(b"}")) {
                        break;
                    }
                }
                let header = String::from_utf8(raw).unwrap();
                assert!(header.starts_with(path));
                assert!(header
                    .to_lowercase()
                    .contains("authorization: bearer fixture"));
                write!(
                    peer,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                )
                .unwrap();
            });
            let result = request(
                Route {
                    base,
                    model: "example".into(),
                    key: "fixture".into(),
                },
                test,
            )
            .unwrap();
            handle.join().unwrap();
            if test {
                assert!(result.is_empty());
            } else {
                assert_eq!(result, ["a", "b"]);
            }
        }
    }
}
