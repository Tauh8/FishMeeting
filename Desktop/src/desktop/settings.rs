use super::panels::*;
use super::*;
use crate::shared::Connection;

#[path = "settings/providers.rs"]
mod catalog;

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Pane {
    #[default]
    Models,
    Providers,
    Live,
    Files,
    Voice,
    Invite,
}
#[derive(Default)]
pub(super) struct Services {
    pub(super) pane: Pane,
    confirm_all: bool,
    picked: Option<&'static str>,
    filter: String,
    edit: Option<catalog::Editor>,
    alias: String,
    feedback: String,
}
impl Services {
    pub(super) fn reset_editor(&mut self) {
        self.edit = None;
        self.picked = None;
        self.confirm_all = false;
        self.filter.clear();
        self.feedback.clear();
        self.alias.clear();
    }
}

const PARTS: [(Pane, &str, &str); 6] = [
    (Pane::Models, "sparkles", "默认模型"),
    (Pane::Providers, "globe", "服务商"),
    (Pane::Live, "waveform", "实时转写"),
    (Pane::Files, "doc.badge.arrow.up", "录音导入"),
    (Pane::Voice, "waveform.circle", "纪要朗读"),
    (Pane::Invite, "lock", "使用邀请码"),
];

fn nav(ui: &mut Ui, r: Rect, current: Pane, invited: bool) -> Pane {
    let mut selected = current;
    let mut y = r.top() + 12.;

    for (part, symbol, name) in PARTS {
        if invited && part != Pane::Invite {
            continue;
        }
        let heading = match part {
            Pane::Models => "语言模型",
            Pane::Live => "语音服务",
            Pane::Invite => "共享配置",
            _ => "",
        };
        if !heading.is_empty() {
            if !invited && part != Pane::Models {
                y += 14.;
            }
            left(ui, pos2(r.left() + 18., y + 10.), heading, 12., true, MUTED);
            y += 26.;
        }
        let row = box_at(r.left() + 8., y, r.width() - 16., 39.);
        let hit = target(ui, row, ("service-nav", part));
        if hit.clicked() {
            selected = part;
        }
        let foreground = if selected == part { BLUE } else { INK };
        if selected == part {
            tile(ui, row, 7, PALE, CLEAR);
        } else if hit.hovered() {
            tile(ui, row, 7, HOVER, CLEAR);
        }
        icon(
            ui,
            pos2(row.left() + 19., row.center().y),
            symbol,
            16.,
            foreground,
        );
        let text = if invited && part == Pane::Invite {
            "邀请配置"
        } else {
            name
        };
        left(
            ui,
            pos2(row.left() + 37., row.center().y),
            text,
            13.5,
            selected == part,
            foreground,
        );
        y += 42.;
    }
    selected
}

fn help(ui: &mut Ui, s: &str) {
    ui.label(label(s, 12.5, false, MUTED).line_height(Some(18.)));
}
fn panel(ui: &mut Ui, render: impl FnOnce(&mut Ui)) {
    card().inner_margin(18).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = vec2(9., 9.);
        render(ui);
    });
}
fn accent(text: &str) -> Button<'_> {
    Button::new(label(text, 13.5, true, WHITE))
        .fill(BLUE)
        .stroke(Stroke::NONE)
        .min_size(vec2(96., 34.))
        .corner_radius(7)
}

impl App {
    pub(super) fn settings_view(&mut self, ui: &mut Ui, area: Rect) {
        let bounds = area.shrink2(vec2(20f32.max((area.width() - 1000.) * 0.5), 18.));
        let tabs = box_at(bounds.left(), bounds.top(), bounds.width(), 38.);
        let old = self.ui_state.settings;
        line(ui, tabs.left_bottom(), tabs.right_bottom());
        let mut x = tabs.left();
        for (i, (name, width)) in [
            ("通用", 60.),
            ("模型与服务", 104.),
            ("点名提醒", 88.),
            ("声纹库", 74.),
        ]
        .into_iter()
        .enumerate()
        {
            let r = box_at(x, tabs.top(), width, tabs.height());
            let hit = target(ui, r, ("settings-tabs", i));
            if hit.clicked() {
                self.ui_state.settings = i;
            }
            let active = self.ui_state.settings == i;
            if active {
                tile(
                    ui,
                    box_at(x + 6., r.bottom() - 2., width - 12., 2.),
                    1,
                    INK,
                    CLEAR,
                );
            }
            center(
                ui,
                r.center() - vec2(0., 2.),
                name,
                14.,
                active,
                if active || hit.hovered() { INK } else { MUTED },
            );
            x += width + 12.;
        }
        if old != self.ui_state.settings {
            self.invitation.clear();
            self.reader.stop();
            self.ui_state.services.reset_editor();
        }
        let mut body = Rect::from_min_max(
            pos2(bounds.left(), tabs.bottom() + 20.),
            bounds.right_bottom(),
        );
        let section = self.ui_state.settings;
        if section == 3 {
            let mut dict = std::mem::take(&mut self.ui_state.dict);
            dict.settings_voices(self, ui, body);
            self.ui_state.dict = dict;
            return;
        }
        if section == 1 {
            let side = if body.width() < 790. { 151. } else { 180. };
            let invited = self.invitation.active();
            if invited {
                self.ui_state.services.pane = Pane::Invite;
            }
            let rows = box_at(
                body.left(),
                body.top(),
                side,
                if invited { 90. } else { 382. },
            );
            let next = nav(
                ui,
                rows,
                self.ui_state.services.pane,
                self.invitation.active(),
            );
            if next != self.ui_state.services.pane {
                self.invitation.clear();
                self.reader.stop();
                self.ui_state.services.reset_editor();
                self.ui_state.services.pane = next;
                if next == Pane::Invite {
                    self.invitation.focus()
                }
            }
            body.min.x = rows.right() + 18.;
        } else {
            body = body.shrink2(vec2(((body.width() - 800.) * 0.5).max(0.), 0.));
        }
        let pane = self.ui_state.services.pane;
        let show_save = section != 1
            || (!self.invitation.active() && !matches!(pane, Pane::Invite | Pane::Providers));
        if show_save {
            let save = box_at(body.right() - 114., body.bottom() - 36., 114., 36.);
            let mut inner = child(ui, save, "save-settings");
            if inner.add_sized(save.size(), accent("保存设置")).clicked() {
                if section == 2 {
                    self.add_alias();
                }
                self.save_config(true);
            }
            body.max.y -= 48.;
        }
        let mut inner = child(ui, body, ("settings-content", section, pane));
        egui::ScrollArea::vertical()
            .id_salt((
                "service-page",
                section,
                pane,
                self.ui_state.services.edit.is_some(),
            ))
            .auto_shrink([false, false])
            .show(&mut inner, |ui| {
                ui.set_width(ui.available_width() - 4.);
                ui.spacing_mut().item_spacing = vec2(10., 14.);
                match section {
                    0 => self.general_settings(ui),
                    2 => self.name_alerts(ui),
                    _ if pane == Pane::Invite => {
                        let previously = self.invitation.active();
                        self.invitation.panel(
                            ui,
                            &mut self.config,
                            self.busy || self.stopping || self.stop.is_some(),
                        );
                        if previously != self.invitation.active() {
                            self.ui_state.model_draft = Config::default();
                            self.ui_state.services.reset_editor();
                            self.ui_state.services.pane = Pane::Invite;
                            self.status = if previously {
                                "已恢复个人模型设置"
                            } else {
                                "邀请配置已启用"
                            }
                            .into();
                        }
                        if self.invitation.active() {
                            panel(ui, |ui| {
                                title(ui, "sparkles", "当前模型");
                                for (key, name, _, _) in catalog::LANES {
                                    let model = self
                                        .config
                                        .route(key)
                                        .map(|v| &v.model)
                                        .unwrap_or(&self.config.model);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(label(name, 13.5, true, INK));
                                        ui.label(model);
                                    });
                                }
                            });
                        }
                    }
                    _ => match pane {
                        Pane::Models => self.default_models(ui),
                        Pane::Providers => self.providers_panel(ui),
                        _ => self.speech_panel(ui, pane),
                    },
                };
                ui.add_space(8.);
            });
    }

    fn add_alias(&mut self) {
        let mut names = crate::reminders::aliases(&self.config.names)
            .map(str::to_string)
            .collect::<Vec<_>>();
        for name in crate::reminders::aliases(&self.ui_state.services.alias) {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                names.push(name.to_string());
            }
        }
        self.config.names = names.join("，");
        self.ui_state.services.alias.clear();
    }

    fn name_alerts(&mut self, ui: &mut Ui) {
        panel(ui, |ui| {
            title(ui, "bell", "点名提醒");
            let mut enabled = !self.config.alerts_off;
            switch(ui, "听到名字时提醒我", &mut enabled);
            self.config.alerts_off = !enabled;
            alert_modes(ui, &mut self.config);
            ui.separator();
            ui.label(label("名字和昵称", 14., true, INK));
            let mut names = crate::reminders::aliases(&self.config.names)
                .map(str::to_string)
                .collect::<Vec<_>>();
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                for (i, name) in names.iter().enumerate() {
                    if ui
                        .add(
                            Button::new(label(&format!("{name}   ×"), 13.5, true, BLUE))
                                .fill(PALE)
                                .stroke(Stroke::NONE)
                                .corner_radius(14),
                        )
                        .on_hover_text("移除称呼")
                        .clicked()
                    {
                        remove = Some(i);
                    }
                }
            });
            if let Some(i) = remove {
                names.remove(i);
                self.config.names = names.join("，");
            }
            ui.horizontal(|ui| {
                let input = ui.add(
                    TextEdit::singleline(&mut self.ui_state.services.alias)
                        .hint_text("输入名字或昵称，按回车添加")
                        .margin(9.)
                        .desired_width(ui.available_width() - 120.),
                );
                if ui
                    .add_enabled(
                        !self.ui_state.services.alias.trim().is_empty(),
                        accent("添加"),
                    )
                    .clicked()
                    || input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    self.add_alias();
                    input.request_focus();
                }
            });
            help(ui, "可以同时添加全名、昵称和常用称呼，用逗号分隔。");
        });
    }

    fn speech_panel(&mut self, ui: &mut Ui, pane: Pane) {
        let (name,service,doc,guide)=match pane {
            Pane::Live=>("实时转写","豆包流式语音识别 2.0","real-time-speech-recognition","在开通管理中选择流式语音识别 2.0，填入同一项目的 API Key。需要区分说话人时请选择均衡或高精度。"),
            Pane::Files=>("录音导入","豆包录音文件识别 2.0","task-submission-http-1","在开通管理中选择录音文件识别 2.0 标准版。也可以使用流式识别处理导入的录音。"),
            _=>("纪要朗读","豆包语音合成 3.0","seed-tts-3-0-http-streaming","开通语音合成 3.0，选择支持的音色，再点击试听。试听使用一小段示例文字。"),
        };
        panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(30., 34.), egui::Sense::hover());
                provider_logo(ui, "volcengine", r.center(), 27.);
                ui.label(label(name, 16., true, INK));
                ui.label(label(service, 13., false, MUTED));
            });
            ui.horizontal_wrapped(|ui|{
                ui.hyperlink_to("前往开通 ↗","https://console.volcengine.com/speech/new/setting/activate?projectName=default");
                ui.hyperlink_to("获取 API Key ↗","https://console.volcengine.com/speech/new/setting/apikeys?projectName=default");
                ui.hyperlink_to("接口文档 ↗",format!("https://docs.volcengine.com/docs/doubao-voice/{doc}?lang=zh"));
                if pane==Pane::Voice {ui.hyperlink_to("音色列表 ↗","https://docs.volcengine.com/docs/doubao-voice/voice-list-3-0-1?lang=zh");}
            });
            ui.collapsing("配置指南", |ui| help(ui, guide));
            ui.separator();
            match pane {
                Pane::Live => {
                    setting(
                        ui,
                        "豆包语音 API Key",
                        &mut self.config.speech,
                        true,
                        "输入火山引擎语音密钥",
                    );
                    live_options(ui, &mut self.config);
                    if ui.link("恢复默认参数").clicked() {
                        self.config.live_asr = Default::default();
                    }
                }
                Pane::Files => {
                    file_options(ui, &mut self.config);
                    if ui.link("恢复默认参数").clicked() {
                        self.config.file_asr = Default::default();
                    }
                }
                _ => {
                    voice_settings(ui, &mut self.config.tts);
                    ui.horizontal_wrapped(|ui| {
                        self.reader
                            .play_button(ui, None, &self.config, &self.tx, &mut self.player);
                        if ui.link("恢复默认参数").clicked() {
                            let key = std::mem::take(&mut self.config.tts.key);
                            self.config.tts = crate::speech::VoiceOptions {
                                key,
                                ..Default::default()
                            };
                        }
                    });
                }
            }
        });
    }
}

fn voice_settings(ui: &mut Ui, o: &mut crate::speech::VoiceOptions) {
    setting(ui, "语音密钥", &mut o.key, true, "留空使用豆包语音 API Key");
    let voices = [
        ("团子", "multi_female_tuanzi_v3_uranus_bigtts"),
        ("悠悠君子", "multi_male_youyoujunzi_v3_uranus_bigtts"),
        ("知性女声", "multi_female_zhixingnv_v3_uranus_bigtts"),
        ("云舟", "multi_male_m191_v3_uranus_bigtts"),
        ("温柔小雅", "multi_female_wenrouxiaoya_v3_uranus_bigtts"),
        ("小天", "multi_male_taocheng_v3_uranus_bigtts"),
        ("阳光青年", "multi_male_yangguangqingnian_v3_uranus_bigtts"),
        ("Jamie", "multi_male_jamie_v3_uranus_bigtts"),
    ];
    ui.horizontal(|ui| {
        caption(ui, "音色");
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(4., 4.);
            for group in voices.chunks(4) {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 12.) / 4.;
                    for (name, voice) in group {
                        let active = o.voice == *voice;
                        let (r, hit) =
                            ui.allocate_exact_size(vec2(width, 32.), egui::Sense::click());
                        let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
                        tile(
                            ui,
                            r,
                            6,
                            if active {
                                PALE
                            } else if hit.hovered() {
                                HOVER
                            } else {
                                SUBTLE
                            },
                            CLEAR,
                        );
                        center(
                            ui,
                            r.center(),
                            name,
                            13.,
                            active,
                            if active { BLUE } else { INK },
                        );
                        if hit.clicked() {
                            o.voice = (*voice).to_string();
                        }
                    }
                });
            }
        });
    });
    setting(ui, "音色 ID", &mut o.voice, false, "输入音色 ID");
    ui.horizontal(|ui| {
        caption(ui, "朗读语言");
        let ids = ["auto", "zh", "en", "ja", "ko", "fr", "de", "es"];
        let mut index = ids
            .iter()
            .position(|v| *v == o.language)
            .unwrap_or(usize::MAX);
        wide_segments(
            ui,
            "tts-lang",
            &["自动", "中", "英", "日", "韩", "法", "德", "西"],
            &mut index,
        );
        if let Some(id) = ids.get(index) {
            if o.language != *id {
                o.language = (*id).to_owned();
            }
        }
    });
    let rates = [16000, 24000, 44100, 48000];
    let mut rate = rates
        .iter()
        .position(|v| *v == o.sample_rate)
        .unwrap_or(usize::MAX);
    segmented_setting(
        ui,
        "采样率",
        &["16 kHz", "24 kHz", "44.1 kHz", "48 kHz"],
        &mut rate,
    );
    if let Some(v) = rates.get(rate) {
        o.sample_rate = *v;
    }
    ui.separator();
    for (name, slider) in [
        (
            "语速",
            egui::Slider::new(&mut o.speed, 0.5..=2.)
                .step_by(0.05)
                .suffix(" ×"),
        ),
        (
            "音量",
            egui::Slider::new(&mut o.volume, 0.5..=2.)
                .step_by(0.05)
                .suffix(" ×"),
        ),
        ("音调", egui::Slider::new(&mut o.pitch, -12..=12)),
    ] {
        ui.horizontal(|ui| {
            caption(ui, name);
            ui.spacing_mut().slider_width = (ui.available_width() - 110.).clamp(110., 360.);
            ui.spacing_mut().interact_size.y = 22.;
            ui.add(slider);
        });
    }
    switch(ui, "音质优先", &mut o.quality_first);
    if ui.link("恢复默认音色").clicked() {
        o.voice = crate::speech::VoiceOptions::default().voice;
    }
}
