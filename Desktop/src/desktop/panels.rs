use super::*;

pub(super) fn title(ui: &mut Ui, symbol: &str, title: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(20., 32.), egui::Sense::hover());
        icon(ui, r.center(), symbol, 17., ACCENT);
        ui.label(label(title, 16., true, INK));
    });
}
pub(super) fn caption(ui: &mut Ui, name: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(126., 36.), egui::Sense::hover());
    left(ui, rect.left_center(), name, 13.5, true, INK);
}
pub(super) fn setting(ui: &mut Ui, name: &str, value: &mut String, secret: bool, hint: &str) {
    ui.horizontal(|ui| {
        caption(ui, name);
        ui.add(
            TextEdit::singleline(value)
                .margin(Margin::symmetric(12, 9))
                .password(secret)
                .desired_width(f32::INFINITY)
                .hint_text(hint),
        );
    });
}
pub(super) fn address(ui: &mut Ui, base: &mut String, key: &mut String) {
    let old = base.clone();
    setting(ui, "服务地址", base, false, "OpenAI 兼容接口地址");
    if providers::changed_origin(&old, base) {
        key.clear();
    }
}
pub(super) fn switch(ui: &mut Ui, name: &str, on: &mut bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), egui::Sense::hover());
    left(ui, r.left_center(), name, 14., false, INK);
    if row_toggle(ui, r, r.right_center() - vec2(22., 0.), name, *on) {
        *on = !*on;
    }
}
pub(super) fn wide_segments(ui: &mut Ui, key: &str, names: &[&str], index: &mut usize) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), egui::Sense::hover());
    segments(ui, r, key, names, index);
}

impl App {
    pub(super) fn general_settings(&mut self, ui: &mut Ui) {
        sheet().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, "globe", "纪要语言");
            wide_segments(
                ui,
                "summary-language",
                &["自动", "中文", "English"],
                &mut self.config.summary_language,
            );
            ui.separator();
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
                    if let Err(e) =
                        std::fs::create_dir_all(&dir).and_then(|_| crate::platform::reveal(&dir))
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
    pub(super) fn task_tabs(&mut self, ui: &mut Ui, tabs: Rect) {
        let pending = self
            .notes
            .iter()
            .flat_map(|n| &n.tasks)
            .filter(|t| !t.done)
            .count();
        segments(
            ui,
            tabs,
            "tasks",
            &[&format!("待完成  {pending}"), "已完成", "全部"],
            &mut self.ui_state.task_filter,
        );
        if let Some(change) = &self.ui_state.task_undo {
            if let Some(left_for) = Duration::from_secs(6).checked_sub(change.at.elapsed()) {
                ui.ctx().request_repaint_after(left_for);
                let mut actions = child(
                    ui,
                    box_at(RAIL + 90., tabs.top(), 226., tabs.height()),
                    "task-change",
                );
                let mut undo = false;
                actions.horizontal_centered(|ui| {
                    ui.label(label(
                        if change.done {
                            "已完成一项待办"
                        } else {
                            "已移回待完成"
                        },
                        13.,
                        false,
                        MUTED,
                    ));
                    undo = ui
                        .add(Button::new(label("撤销", 13., true, ACCENT)).frame(false))
                        .clicked();
                });
                if undo {
                    self.undo_task();
                }
            } else {
                self.ui_state.task_undo = None;
            }
        }
    }
    pub(super) fn tasks(&mut self, ui: &mut Ui) {
        let mut open = None;
        let filter = self.ui_state.task_filter;
        let mut empty = true;
        for (i, n) in self.notes.iter_mut().enumerate() {
            let visible = |t: &Todo| filter == 2 || usize::from(t.done) == filter;
            if !n.tasks.iter().any(visible) {
                continue;
            }
            if !empty {
                ui.separator();
            }
            empty = false;
            let mut changed = false;
            sheet().show(ui, |ui| {
                ui.set_width(ui.available_width());
                if ui.link(label(&n.title, 16., true, INK)).clicked() && !self.busy {
                    open = Some(i);
                }
                for item in n.tasks.iter_mut().filter(|t| visible(t)) {
                    let text = label(&item.text, 14., false, if item.done { MUTED } else { INK });
                    ui.horizontal_wrapped(|ui| {
                        let text = if item.done {
                            text.strikethrough()
                        } else {
                            text
                        };
                        if checkbox(ui, &mut item.done, text).changed() {
                            changed = true;
                            self.ui_state.task_undo = Some(TaskChange {
                                meeting: n.id.clone(),
                                task: item.id.clone(),
                                done: item.done,
                                at: Instant::now(),
                            });
                        }
                        for info in [&item.owner, &item.deadline].into_iter().flatten() {
                            ui.label(label(info, 12.5, false, MUTED));
                        }
                    });
                }
            });
            if changed {
                let _ = self.writer.send(n.clone());
            }
        }
        if empty {
            let (title, hint) = match filter {
                1 => ("还没有已完成的待办", "勾选待办后，可在这里回顾"),
                0 if self.notes.iter().any(|n| !n.tasks.is_empty()) => {
                    ("待办已全部完成", "切换到「已完成」查看记录")
                }
                _ => ("暂无待办", "纪要里的行动项会自动出现在这里"),
            };
            placeholder(ui, Art::Checklist, title, hint);
        }
        if let Some(i) = open {
            self.open(i);
        }
    }

    fn undo_task(&mut self) {
        let Some(change) = self.ui_state.task_undo.take() else {
            return;
        };
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == change.meeting) {
            if let Some(t) = n
                .tasks
                .iter_mut()
                .find(|t| t.id == change.task && t.done == change.done)
            {
                t.done = !change.done;
                let _ = self.writer.send(n.clone());
            }
        }
    }

    pub(crate) fn offer_setup(&mut self) {
        let c = &self.config;
        if c.setup_seen
            || !self.notes.is_empty()
            || !self.status.is_empty()
            || self.invitation.active()
            || self.invitation.has_error()
            || [&c.speech, &c.file_key, &c.tts.key, &c.key]
                .iter()
                .any(|key| !key.is_empty())
            || c.routes.values().any(|r| !r.key.is_empty())
            || self
                .preferences
                .connections()
                .iter()
                .any(|s| !s.key.is_empty())
        {
            return;
        }
        self.ui_state.dialog = Some(Dialog::Setup);
    }

    fn import_pane(&self) -> settings::Pane {
        if self.config.file_asr.streaming {
            settings::Pane::Live
        } else {
            settings::Pane::Files
        }
    }
    pub(super) fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.ui_state.dialog else {
            return;
        };
        let mut close = false;
        let mut setup_choice = None;
        let modal = egui::Modal::new(Id::new("choose"))
            .frame(card().shadow(egui::epaint::Shadow {
                offset: [0, 8],
                blur: 35,
                spread: 1,
                color: Color32::from_black_alpha(25),
            }))
            .backdrop_color(Color32::from_rgba_unmultiplied(24, 36, 58, 46))
            .show(ctx, |ui| {
                ui.set_width(446.);
                ui.horizontal(|ui| {
                    ui.label(label(
                        match kind {
                            Dialog::Setup => "欢迎使用 FishMeeting",
                            Dialog::Notice => "提示详情",
                            Dialog::Names => "点名提醒",
                            Dialog::Window => "选择会议窗口",
                            Dialog::Materials => "会议材料",
                            Dialog::Project(None) if self.page == Page::Library => "新建项目",
                            Dialog::Project(_) => "选择项目",
                            Dialog::Phone => "连接 iPhone",
                            Dialog::ImportSetup => "开启录音导入",
                            Dialog::Transcribe => "转写本场录音",
                            Dialog::Rename => "修改会议名称",
                        },
                        18.,
                        true,
                        INK,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if matches!(kind, Dialog::Setup) {
                            close = ui
                                .add(
                                    Button::new(label("先用本机录音", 13., true, ACCENT))
                                        .frame(false),
                                )
                                .on_hover_text("以后可在「设置 → 模型与服务」中开启转写与纪要")
                                .clicked();
                        } else if ui.button("关闭").clicked() {
                            close = true;
                        }
                    });
                });
                match kind {
                    Dialog::Setup => {
                        ui.label(label("开启实时转写和 AI 纪要", 14., false, MUTED));
                        ui.add_space(3.);
                        for (pane, glyph, name, detail) in [
                            (
                                settings::Pane::Invite,
                                Art::Invite,
                                "输入邀请码",
                                if self.invitation.needs_profile() {
                                    "选择邀请人发来的邀请文件，再输入邀请码"
                                } else {
                                    "使用邀请人共享的模型和语音服务"
                                },
                            ),
                            (
                                settings::Pane::Providers,
                                Art::Services,
                                "自己配置模型",
                                "选择服务商，填写自己的 API Key",
                            ),
                        ] {
                            let (r, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 76.),
                                egui::Sense::hover(),
                            );
                            let response = illustrated_action(ui, r, glyph, name, detail, false);
                            if response.clicked() {
                                setup_choice = Some(pane);
                                close = true;
                            }
                        }
                    }
                    Dialog::Notice => {
                        ui.add_space(8.);
                        egui::ScrollArea::vertical()
                            .max_height(ui.ctx().screen_rect().height() * 0.52)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(&self.ui_state.input)
                                        .selectable(true)
                                        .wrap(),
                                );
                            });
                        if self.ui_state.input.starts_with("会议助手 ·")
                            || self.ui_state.input.starts_with("会中纪要更新失败")
                            || self.ui_state.input.contains("纪要生成失败")
                            || self.ui_state.input.contains("话题")
                        {
                            let path = root().join("Diagnostics").join("model-events.jsonl");
                            if path.is_file() && ui.link("显示模型日志文件").clicked() {
                                let _ = crate::platform::reveal(&path);
                            }
                        }
                        if self.ui_state.input.starts_with("豆包实时转写") {
                            let path = root().join("Diagnostics").join("realtime-asr.jsonl");
                            if path.is_file() && ui.link("显示转写日志文件").clicked() {
                                let _ = crate::platform::reveal(&path);
                            }
                        }
                    }
                    Dialog::Project(idx) => {
                        let creating = idx.is_none() && self.page == Page::Library;
                        let projects = self.projects();
                        let mut choice = None;
                        ui.horizontal(|ui| {
                            let edit = ui.add(
                                TextEdit::singleline(&mut self.ui_state.input)
                                    .margin(9.)
                                    .hint_text(if creating {
                                        "项目名称"
                                    } else {
                                        "搜索或输入新项目名称"
                                    })
                                    .desired_width(274.),
                            );
                            if std::mem::take(&mut self.ui_state.dialog_focus) {
                                edit.request_focus();
                            }
                            let value = self.ui_state.input.trim();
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
                                if creating {
                                    return;
                                }
                                if self.ui_state.input.is_empty() && ui.button("不归档").clicked()
                                {
                                    choice = Some(String::new());
                                }
                                for p in projects
                                    .iter()
                                    .filter(|v| v.contains(self.ui_state.input.trim()))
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
                                self.ui_state.project_filter = p;
                            } else {
                                self.project = p;
                            }
                            close = true;
                        }
                    }
                    Dialog::ImportSetup => {
                        ui.label(label(
                            "配置豆包语音后，即可将音频或视频转为逐字稿。",
                            14.,
                            false,
                            INK,
                        ));
                        ui.add_space(6.);
                        ui.horizontal(|ui| {
                            if ui.add(primary("配置录音导入")).clicked() {
                                self.model_settings(self.import_pane());
                                close = true;
                            }
                            if !self.invitation.active() && ui.link("使用邀请码").clicked() {
                                self.model_settings(settings::Pane::Invite);
                                close = true;
                            }
                        });
                    }
                    Dialog::Names => {
                        ui.label("名字和昵称");
                        let input = ui.add(
                            TextEdit::singleline(&mut self.ui_state.input)
                                .hint_text("多个名字用逗号分隔")
                                .margin(10.)
                                .desired_width(f32::INFINITY),
                        );
                        if std::mem::take(&mut self.ui_state.dialog_focus) {
                            input.request_focus();
                        }
                        let enabled = !self.ui_state.input.trim().is_empty();
                        let enter = enabled
                            && input.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if enter
                            || ui
                                .add_enabled(
                                    enabled,
                                    primary(
                                        if self.config.names.is_empty() || self.config.alerts_off {
                                            "开启提醒"
                                        } else {
                                            "保存名字"
                                        },
                                    ),
                                )
                                .clicked()
                        {
                            self.config.names = self.ui_state.input.trim().to_owned();
                            self.config.alerts_off = false;
                            self.save_config(false);
                            close = true;
                        }
                    }
                    Dialog::Materials => close |= self.materials_panel(ui),
                    Dialog::Window => {
                        let search = ui.add(
                            TextEdit::singleline(&mut self.ui_state.input)
                                .margin(9.)
                                .hint_text("搜索应用或窗口")
                                .desired_width(f32::INFINITY),
                        );
                        if std::mem::take(&mut self.ui_state.dialog_focus) {
                            search.request_focus();
                        }
                        let selected = self
                            .capture
                            .as_ref()
                            .map(|c| &c.window)
                            .or(self.window.as_ref())
                            .map(|w| (w.pid, w.handle));
                        if ui
                            .selectable_label(
                                selected.is_none(),
                                if self.stop.is_some() {
                                    "停止采集画面"
                                } else {
                                    "不截图"
                                },
                            )
                            .clicked()
                        {
                            self.choose_window(None);
                            close = true;
                        }
                        let mut pick = None;
                        egui::ScrollArea::vertical()
                            .max_height(310.)
                            .show(ui, |ui| {
                                let query = self.ui_state.input.trim().to_lowercase();
                                let mut matches = self
                                    .windows
                                    .iter()
                                    .filter(|w| w.title.to_lowercase().contains(&query))
                                    .peekable();
                                if matches.peek().is_none() {
                                    if self.scanning && self.windows.is_empty() {
                                        loading(ui, "正在查找窗口");
                                    } else if query.is_empty() {
                                        ui.label("请打开要记录的会议或课件窗口");
                                    } else {
                                        ui.horizontal(|ui| {
                                            ui.label("没找到匹配的窗口");
                                            if ui.link("清除搜索").clicked() {
                                                self.ui_state.input.clear();
                                                search.request_focus();
                                            }
                                        });
                                    }
                                }
                                for w in matches {
                                    let text = if w.hidden {
                                        format!("后台  ·  {}", w.title)
                                    } else {
                                        w.title.clone()
                                    };
                                    let row = egui::Button::new(text)
                                        .selected(selected == Some((w.pid, w.handle)))
                                        .truncate();
                                    if ui
                                        .add_sized([ui.available_width() - 5., 32.], row)
                                        .on_hover_text(&w.title)
                                        .clicked()
                                    {
                                        pick = Some(w.clone());
                                    }
                                }
                            });
                        if let Some(w) = pick {
                            self.choose_window(Some(w));
                            close = true;
                        }
                    }
                    Dialog::Phone => self.phone(ui),
                    Dialog::Rename => {
                        let edit = ui.add(
                            TextEdit::singleline(&mut self.ui_state.input)
                                .desired_width(f32::INFINITY)
                                .hint_text("会议名称")
                                .margin(9.),
                        );
                        if std::mem::take(&mut self.ui_state.dialog_focus) {
                            edit.request_focus();
                        }
                        let name = self.ui_state.input.trim();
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
                        if self.ui_state.tracks.is_empty() {
                            ui.label("没有可读取的录音");
                            return;
                        }
                        ui.label(label(
                            if self.config.file_asr.streaming {
                                "豆包流式语音识别 2.0"
                            } else {
                                "豆包录音文件识别 2.0"
                            },
                            15.,
                            true,
                            INK,
                        ));
                        for t in &mut self.ui_state.tracks {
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
                        if !self.config.can_import() {
                            if ui.button("配置录音识别").clicked() {
                                self.model_settings(self.import_pane());
                                close = true;
                            }
                        } else if ui
                            .add_enabled(
                                self.ui_state.tracks.iter().any(|t| t.selected),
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
            self.ui_state.dialog = None;
            if matches!(kind, Dialog::Setup) {
                if let Some(pane) = setup_choice {
                    self.model_settings(pane);
                }
                self.config.setup_seen = true;
                self.save_config(false);
            }
        }
    }
}
pub(super) fn alert_modes(ui: &mut Ui, c: &mut Config) {
    let mut mode = usize::from(c.strong_alert);
    ui.horizontal(|ui| {
        ui.label("提醒方式");
        wide_segments(ui, "alert-style", &["静默高亮", "强提醒"], &mut mode);
    });
    c.strong_alert = mode == 1;
}

pub(super) fn segmented_setting(ui: &mut Ui, name: &str, labels: &[&str], selected: &mut usize) {
    ui.horizontal(|ui| {
        caption(ui, name);
        wide_segments(ui, name, labels, selected);
    });
}

fn option_rows(ui: &mut Ui, options: &mut [(&str, &mut bool, bool)]) {
    ui.separator();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = if ui.available_width() < 550. {
            32.
        } else {
            64.
        };
        for row in options.chunks_mut(2) {
            ui.columns(2, |cols| {
                for (col, (name, on, enabled)) in cols.iter_mut().zip(row.iter_mut()) {
                    col.add_enabled_ui(*enabled, |ui| {
                        ui.set_width(ui.available_width());
                        switch(ui, name, on);
                    })
                    .response
                    .on_disabled_hover_text("低延迟模式不支持说话人区分");
                }
            });
        }
    });
}

pub(super) fn live_options(ui: &mut Ui, c: &mut Config) {
    let live = &mut c.live_asr;
    let mut choice = match live.delay.as_str() {
        "low" => 0,
        "medium" => 1,
        _ => 2,
    };
    segmented_setting(ui, "识别模式", &["低延迟", "均衡", "高精度"], &mut choice);
    live.delay = ["low", "medium", "high"][choice].into();
    if live.delay == "low" {
        ui.small("低延迟模式下暂停区分说话人。");
    }
    let rates = [8000, 16000, 24000, 48000];
    let mut index = rates.iter().position(|r| *r == live.rate).unwrap_or(1);
    segmented_setting(
        ui,
        "采样率",
        &["8 kHz", "16 kHz", "24 kHz", "48 kHz"],
        &mut index,
    );
    live.rate = rates[index];
    ui.horizontal(|ui| {
        caption(ui, "静音断句");
        ui.spacing_mut().slider_width = (ui.available_width() - 120.).clamp(110., 360.);
        ui.spacing_mut().interact_size.y = 22.;
        ui.add(egui::Slider::new(&mut live.silence_ms, 100..=5000).suffix(" ms"));
    });
    option_rows(
        ui,
        &mut [
            ("区分说话人", &mut live.text.speakers, live.delay != "low"),
            ("自动标点", &mut live.text.punctuation, true),
            ("数字规范化", &mut live.text.normalize_numbers, true),
            ("去口头禅", &mut live.text.remove_fillers, true),
            ("字词时间戳", &mut live.word_timestamps, true),
        ],
    );
}
pub(super) fn file_options(ui: &mut Ui, c: &mut Config) {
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
    segmented_setting(ui, "说话人模式", &["自动", "对话", "多人会议"], &mut choice);
    file.speaker_mode = ["automatic", "200", "300"][choice].into();
    option_rows(
        ui,
        &mut [
            ("区分说话人", &mut file.text.speakers, true),
            ("自动标点", &mut file.text.punctuation, true),
            ("数字规范化", &mut file.text.normalize_numbers, true),
            ("去口头禅", &mut file.text.remove_fillers, true),
            ("自动判断语言", &mut file.detect_language, true),
            ("按静音断句", &mut file.split_on_silence, true),
        ],
    );
    if file.split_on_silence {
        ui.add(egui::Slider::new(&mut file.silence_ms, 300..=5000).text("静音断句（毫秒）"));
    }
}
