use super::*;

fn title(ui: &mut Ui, symbol: &str, title: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(32.), egui::Sense::hover());
        tile(ui, r, 10, PALE, CLEAR);
        icon(ui, r.center(), symbol, 17., BLUE);
        ui.label(label(title, 16., true, INK));
    });
}
fn setting(ui: &mut Ui, name: &str, value: &mut String, secret: bool, hint: &str) {
    ui.horizontal(|ui| {
        ui.add_sized([126., 36.], egui::Label::new(label(name, 13.5, true, INK)));
        ui.add(
            TextEdit::singleline(value)
                .margin(Margin::symmetric(12, 9))
                .password(secret)
                .desired_width(f32::INFINITY)
                .hint_text(hint),
        );
    });
}
fn address(ui: &mut Ui, base: &mut String, key: &mut String) {
    let old = base.clone();
    setting(ui, "服务地址", base, false, "OpenAI 兼容接口地址");
    if providers::changed_origin(&old, base) {
        key.clear();
    }
}
fn switch(ui: &mut Ui, name: &str, on: &mut bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), egui::Sense::hover());
    left(ui, r.left_center(), name, 14., false, INK);
    if toggle(ui, box_at(r.right() - 44., r.top(), 44., 36.), name, *on) {
        *on = !*on;
    }
}
fn wide_segments(ui: &mut Ui, key: &str, names: &[&str], index: &mut usize) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), egui::Sense::hover());
    segments(ui, r, key, names, index);
}

impl App {
    pub(super) fn settings(&mut self, ui: &mut Ui) {
        wide_segments(
            ui,
            "settings-tabs",
            &["通用", "模型与服务", "点名提醒"],
            &mut self.mac.settings,
        );
        ui.add_space(5.);
        match self.mac.settings {
            0 => {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    title(ui, "rectangle.on.rectangle", "会议检测");
                    switch(ui, "检测会议窗口并提醒", &mut self.config.detect);
                    ui.separator();
                    title(ui, "arrow.triangle.2.circlepath", "软件更新");
                    self.updater.settings(ui);
                    ui.separator();
                    title(ui, "folder", "本机存储");
                    ui.horizontal_wrapped(|ui| {
                        ui.label("录音、截图与会议纪要");
                        if ui.link("打开会议文件夹").clicked() {
                            let dir = crate::library::directory();
                            if let Err(e) = std::fs::create_dir_all(&dir)
                                .and_then(|_| std::process::Command::new("open").arg(dir).spawn())
                            {
                                self.status = e.to_string();
                            }
                        }
                    });
                    ui.separator();
                    ui.label(label(
                        concat!("FishMeeting   ·   ", env!("CARGO_PKG_VERSION")),
                        13.,
                        false,
                        MUTED,
                    ));
                });
            }
            1 => {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        title(ui, "waveform", "实时转写与录音导入");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .button(label("从 FishMeeting 导入", 13., true, BLUE))
                                .clicked()
                            {
                                self.status = match providers::import(&mut self.config) {
                                    Ok(()) => "已读取配置，点击「保存设置」在此版本保留。".into(),
                                    Err(e) => e.to_string(),
                                };
                            }
                        });
                    });
                    setting(
                        ui,
                        "豆包语音 API Key",
                        &mut self.config.speech,
                        true,
                        "输入火山引擎语音密钥",
                    );
                    ui.label(label(
                        "豆包流式语音识别 2.0  ·  录音文件识别 2.0",
                        12.5,
                        false,
                        MUTED,
                    ));
                    asr_options(ui, &mut self.config);
                    ui.collapsing("纪要朗读 · 豆包 TTS 3.0", |ui| {
                        crate::speech::settings(ui, &mut self.config.tts)
                    });
                });
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    title(ui, "sparkles", "会后纪要与默认模型");
                    let c = &mut self.config;
                    address(ui, &mut c.base, &mut c.key);
                    setting(ui, "模型名称", &mut c.model, false, "输入模型 ID");
                    setting(ui, "模型 API Key", &mut c.key, true, "输入模型服务密钥");
                    switch(ui, "向纪要模型发送所选窗口的截图", &mut c.images);
                    ui.add(
                        TextEdit::multiline(&mut c.template)
                            .hint_text("纪要偏好，例如按课程知识点和例题整理")
                            .desired_width(f32::INFINITY)
                            .desired_rows(2)
                            .margin(8.),
                    );
                    for (slot, title) in [
                        ("fast", "会中快总结"),
                        ("slow", "会中慢总结"),
                        ("chat", "会议助手"),
                    ] {
                        ui.push_id(slot, |ui| {
                            let mut separate = c.routes.contains_key(slot);
                            switch(ui, &format!("{title}使用独立模型"), &mut separate);
                            if separate {
                                if !c.routes.contains_key(slot) {
                                    let config = c.for_lane(slot);
                                    c.routes.insert(
                                        slot.into(),
                                        providers::Route {
                                            key: config.key,
                                            model: config.model,
                                            base: config.base,
                                        },
                                    );
                                }
                                let route = c.routes.get_mut(slot).unwrap();
                                address(ui, &mut route.base, &mut route.key);
                                setting(ui, "模型名称", &mut route.model, false, "输入模型 ID");
                                setting(ui, "模型 API Key", &mut route.key, true, "输入模型密钥");
                            } else {
                                c.routes.remove(slot);
                            }
                        });
                    }
                });
            }
            _ => {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    title(ui, "bell", "点名提醒");
                    let mut enabled = !self.config.alerts_off;
                    switch(ui, "听到名字时提醒我", &mut enabled);
                    self.config.alerts_off = !enabled;
                    setting(
                        ui,
                        "名字和昵称",
                        &mut self.config.names,
                        false,
                        "多个名字用逗号分隔",
                    );
                    alert_modes(ui, &mut self.config);
                });
            }
        }
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(primary("保存设置")).clicked() {
                    self.save_config(true);
                }
            });
        });
    }

    pub(super) fn tasks(&mut self, ui: &mut Ui) {
        let mut open = None;
        let pending = self
            .notes
            .iter()
            .flat_map(|n| &n.tasks)
            .filter(|t| !t.done)
            .count();
        wide_segments(
            ui,
            "tasks",
            &[&format!("待完成  {pending}"), "已完成", "全部"],
            &mut self.mac.task_filter,
        );
        let filter = self.mac.task_filter;
        let mut empty = true;
        for (i, n) in self.notes.iter_mut().enumerate() {
            let visible = |t: &Todo| filter == 2 || usize::from(t.done) == filter;
            if !n.tasks.iter().any(visible) {
                continue;
            }
            empty = false;
            let mut changed = false;
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                if ui.link(label(&n.title, 15., true, BLUE)).clicked() && !self.busy {
                    open = Some(i);
                }
                for item in n.tasks.iter_mut().filter(|t| visible(t)) {
                    let text = label(&item.text, 14., false, if item.done { MUTED } else { INK });
                    changed |= ui.checkbox(&mut item.done, text).changed();
                }
            });
            if changed {
                let _ = self.writer.send(n.clone());
            }
        }
        if empty {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(34.);
                ui.vertical_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(38.), egui::Sense::hover());
                    icon(ui, r.center(), "checkmark.circle", 34., BLUE);
                    ui.label(label(
                        if filter == 1 {
                            "还没有已完成的待办"
                        } else {
                            "暂无待办"
                        },
                        16.,
                        true,
                        INK,
                    ));
                    if filter != 1 {
                        ui.colored_label(MUTED, "纪要中的行动项会自动出现在这里。");
                    }
                });
                ui.add_space(34.);
            });
        }
        if let Some(i) = open {
            self.open(i);
        }
    }

    pub(super) fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.mac.dialog else {
            return;
        };
        let mut close = false;
        let modal = egui::Modal::new(Id::new("choose"))
            .frame(card().shadow(egui::epaint::Shadow {
                offset: [0, 8],
                blur: 35,
                spread: 1,
                color: Color32::from_black_alpha(25),
            }))
            .backdrop_color(Color32::from_rgba_unmultiplied(21, 34, 67, 55))
            .show(ctx, |ui| {
                ui.set_width(414.);
                ui.horizontal(|ui| {
                    ui.label(label(
                        match kind {
                            Dialog::Notice => "异常详情",
                            Dialog::Model => "模型与服务",
                            Dialog::Names => "点名提醒",
                            Dialog::Window => "选择会议窗口",
                            Dialog::Project(_) => "选择项目",
                            Dialog::Phone => "连接 iPhone",
                            Dialog::Transcribe => "转写本场录音",
                            Dialog::Rename => "修改会议名称",
                        },
                        18.,
                        true,
                        INK,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("关闭").clicked() {
                            close = true;
                        }
                    });
                });
                match kind {
                    Dialog::Notice => {
                        ui.add_space(8.);
                        ui.add(egui::Label::new(&self.mac.input).selectable(true).wrap());
                        if self.mac.input.starts_with("豆包实时转写") {
                            let path = root().join("Diagnostics").join("realtime-asr.jsonl");
                            if path.is_file() && ui.link("在访达中显示转写日志").clicked()
                            {
                                let _ = std::process::Command::new("open")
                                    .arg("-R")
                                    .arg(path)
                                    .spawn();
                            }
                        }
                    }
                    Dialog::Project(idx) => {
                        let projects = self.projects();
                        let mut choice = None;
                        ui.horizontal(|ui| {
                            let edit = ui.add(
                                TextEdit::singleline(&mut self.mac.input)
                                    .margin(9.)
                                    .hint_text("搜索或输入新项目名称")
                                    .desired_width(274.),
                            );
                            let value = self.mac.input.trim();
                            let exists = projects.iter().any(|name| name == value);
                            if (ui
                                .add_enabled(
                                    !value.is_empty(),
                                    Button::new(if exists {
                                        "选择项目"
                                    } else {
                                        "新建项目"
                                    }),
                                )
                                .clicked()
                                || (edit.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                                && !value.is_empty()
                            {
                                choice = Some(value.to_string());
                            }
                        });
                        egui::ScrollArea::vertical()
                            .max_height(260.)
                            .show(ui, |ui| {
                                if self.mac.input.is_empty() && ui.button("不归档").clicked() {
                                    choice = Some(String::new());
                                }
                                for p in projects
                                    .iter()
                                    .filter(|v| v.contains(self.mac.input.trim()))
                                {
                                    if ui
                                        .add(Button::new(p).frame(false).min_size(vec2(400., 32.)))
                                        .clicked()
                                    {
                                        choice = Some(p.clone());
                                    }
                                }
                            });
                        if let Some(p) = choice {
                            if !p.is_empty() && !self.config.projects.contains(&p) {
                                self.config.projects.push(p.clone());
                                self.save_config(false);
                            }
                            if let Some(idx) = idx {
                                self.notes[idx].project = p;
                                let _ = self.writer.send(self.notes[idx].clone());
                                if self.page == Page::Meeting {
                                    self.dirty = true;
                                }
                            } else if self.page == Page::Library {
                                self.mac.project_filter = p;
                            } else {
                                self.project = p;
                            }
                            close = true;
                        }
                    }
                    Dialog::Names => {
                        ui.label("名字和昵称");
                        ui.add(
                            TextEdit::singleline(&mut self.mac.input)
                                .hint_text("多个名字用逗号分隔")
                                .margin(10.)
                                .desired_width(f32::INFINITY),
                        );
                        if ui
                            .add_enabled(!self.mac.input.trim().is_empty(), primary("开启提醒"))
                            .clicked()
                        {
                            self.config.names = self.mac.input.trim().to_owned();
                            self.config.alerts_off = false;
                            self.save_config(false);
                            close = true;
                        }
                    }
                    Dialog::Window => {
                        ui.add(
                            TextEdit::singleline(&mut self.mac.input)
                                .margin(9.)
                                .hint_text("搜索应用或窗口")
                                .desired_width(f32::INFINITY),
                        );
                        if ui
                            .selectable_label(self.window.is_none(), "不截图")
                            .clicked()
                        {
                            self.window = None;
                            close = true;
                        }
                        egui::ScrollArea::vertical()
                            .max_height(310.)
                            .show(ui, |ui| {
                                if self.windows.is_empty() {
                                    ui.label("暂未找到可用窗口");
                                }
                                for w in self.windows.iter().filter(|w| {
                                    w.title
                                        .to_lowercase()
                                        .contains(&self.mac.input.to_lowercase())
                                }) {
                                    if ui
                                        .selectable_label(
                                            self.window
                                                .as_ref()
                                                .is_some_and(|a| a.handle == w.handle),
                                            &w.title,
                                        )
                                        .clicked()
                                    {
                                        self.window = Some(w.clone());
                                        close = true;
                                    }
                                }
                            });
                    }
                    Dialog::Model => {
                        let draft = &mut self.mac.model_draft;
                        if ui
                            .button(label("从 FishMeeting 导入", 13., true, BLUE))
                            .clicked()
                        {
                            match providers::import(draft) {
                                Err(e) => self.mac.input = e.to_string(),
                                Ok(()) => {
                                    *draft = draft.for_lane("chat");
                                    self.mac.input.clear();
                                }
                            }
                        }
                        address(ui, &mut draft.base, &mut draft.key);
                        setting(ui, "模型名称", &mut draft.model, false, "输入模型 ID");
                        setting(ui, "模型 API Key", &mut draft.key, true, "输入模型密钥");
                        if !self.mac.input.is_empty() {
                            ui.colored_label(MUTED, &self.mac.input);
                        }
                        if ui.add(primary("保存设置")).clicked() {
                            self.config.routes.insert(
                                "chat".into(),
                                providers::Route {
                                    base: draft.base.clone(),
                                    model: draft.model.clone(),
                                    key: draft.key.clone(),
                                },
                            );
                            self.save_config(false);
                            close = true;
                        }
                    }
                    Dialog::Phone => self.phone(ui),
                    Dialog::Rename => {
                        let edit = ui.add(
                            TextEdit::singleline(&mut self.mac.input)
                                .desired_width(f32::INFINITY)
                                .hint_text("会议名称")
                                .margin(9.),
                        );
                        let name = self.mac.input.trim();
                        if (ui.add_enabled(!name.is_empty(), primary("保存")).clicked()
                            || edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                            && !name.is_empty()
                        {
                            let n = &mut self.notes[self.selected];
                            n.title = name.to_owned();
                            n.placeholder = Some(false);
                            self.dirty = true;
                            close = true;
                        }
                    }
                    Dialog::Transcribe => {
                        ui.label(label("豆包录音文件识别 2.0", 15., true, INK));
                        if self.mac.tracks.is_empty() {
                            ui.label("没有可读取的录音");
                        }
                        for t in &mut self.mac.tracks {
                            let available = t.seconds.is_none_or(|s| s < 18000.);
                            let duration = t.seconds.map(stamp).unwrap_or_default();
                            let text = if available {
                                format!("{}   {duration}", t.label)
                            } else {
                                format!("{}   需小于 5 小时", t.label)
                            };
                            ui.add_enabled(available, egui::Checkbox::new(&mut t.selected, text));
                        }
                        ui.label("所选音轨将上传到火山引擎，按各自时长计费。");
                        if !self.notes[self.selected].lines.is_empty() {
                            ui.label("成功后备份原转写和人物标注，再替换全文。已有纪要保留。");
                        }
                        if self.config.file_key.trim().is_empty()
                            && self.config.speech.trim().is_empty()
                        {
                            if ui.button("配置录音识别").clicked() {
                                self.go(Page::Settings);
                                self.mac.settings = 1;
                                close = true;
                            }
                        } else if ui
                            .add_enabled(
                                self.mac.tracks.iter().any(|t| t.selected),
                                primary("上传并转写"),
                            )
                            .clicked()
                        {
                            self.transcribe_recording();
                            close = true;
                        }
                    }
                }
            });
        if close || modal.should_close() {
            self.mac.dialog = None;
        }
    }
}
fn alert_modes(ui: &mut Ui, c: &mut Config) {
    let mut mode = usize::from(c.strong_alert);
    ui.horizontal(|ui| {
        ui.label("提醒方式");
        wide_segments(ui, "alert-style", &["静默高亮", "强提醒"], &mut mode);
    });
    c.strong_alert = mode == 1;
}

fn asr_options(ui: &mut Ui, c: &mut Config) {
    ui.collapsing("实时转写参数", |ui| {
        let live = &mut c.live_asr;
        let mut choice = match live.delay.as_str() {
            "low" => 0,
            "medium" => 1,
            _ => 2,
        };
        wide_segments(ui, "quality", &["低延迟", "均衡", "高精度"], &mut choice);
        live.delay = ["low", "medium", "high"][choice].into();
        let rates = [8000, 16000, 24000, 48000];
        let mut index = rates.iter().position(|r| *r == live.rate).unwrap_or(1);
        wide_segments(
            ui,
            "sample-rate",
            &["8 kHz", "16 kHz", "24 kHz", "48 kHz"],
            &mut index,
        );
        live.rate = rates[index];
        ui.add(egui::Slider::new(&mut live.silence_ms, 100..=5000).text("静音断句（毫秒）"));
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                live.delay != "low",
                egui::Checkbox::new(&mut live.text.speakers, "区分说话人"),
            )
            .on_disabled_hover_text("低延迟模式不支持说话人区分");
            ui.checkbox(&mut live.text.punctuation, "自动标点");
            ui.checkbox(&mut live.text.normalize_numbers, "数字规范化");
            ui.checkbox(&mut live.text.remove_fillers, "去口头禅");
            ui.checkbox(&mut live.word_timestamps, "字词时间戳");
        });
    });
    ui.collapsing("录音导入参数", |ui| {
        let file = &mut c.file_asr;
        switch(ui, "导入录音时使用流式识别", &mut file.streaming);
        if file.streaming {
            return;
        }
        setting(
            ui,
            "录音识别密钥",
            &mut c.file_key,
            true,
            "留空沿用豆包语音密钥",
        );
        let mut choice = match file.speaker_mode.as_str() {
            "200" => 1,
            "300" => 2,
            _ => 0,
        };
        wide_segments(ui, "speakers", &["自动", "对话", "多人会议"], &mut choice);
        file.speaker_mode = ["automatic", "200", "300"][choice].into();
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut file.text.speakers, "区分说话人");
            ui.checkbox(&mut file.text.punctuation, "自动标点");
            ui.checkbox(&mut file.text.normalize_numbers, "数字规范化");
            ui.checkbox(&mut file.text.remove_fillers, "去口头禅");
            ui.checkbox(&mut file.detect_language, "自动判断语言");
            ui.checkbox(&mut file.split_on_silence, "按静音断句");
        });
        if file.split_on_silence {
            ui.add(egui::Slider::new(&mut file.silence_ms, 300..=5000).text("静音断句（毫秒）"));
        }
    });
}
