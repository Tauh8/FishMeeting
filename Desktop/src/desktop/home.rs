use super::*;

impl App {
    pub(crate) fn home(&mut self, ui: &mut Ui) {
        if self.query.is_empty() {
            if let Some(w) = self.meeting_prompt.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(label(&format!("检测到 {}", w.title), 14., true, INK));
                    if ui
                        .button(if w.handle == 0 {
                            "准备记录"
                        } else {
                            "关联窗口"
                        })
                        .clicked()
                    {
                        self.window = (w.handle != 0).then_some(w);
                        self.meeting_prompt = None;
                    }
                    if ui.button("忽略").clicked() {
                        self.meeting_prompt = None;
                    }
                });
            }
            self.hero(ui);
            ui.add_space(10.);
        }
        self.library(ui, true);
        if self.ui_state.dialog.is_none() && !self.busy && self.page == Page::Home {
            if let Some(path) =
                ui.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
            {
                self.import_file(path);
            }
        }
    }
    fn hero(&mut self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 350.), egui::Sense::hover());
        let compact = r.width() < 865.;
        let pad = if compact { 12. } else { 24. };
        let x = r.left() + pad;
        let y = r.top();
        let side = (r.width() * 0.328).clamp(211., 365.);
        let right = r.right() - pad - side;
        let width = right - x - if compact { 30. } else { 60. };
        let end = x + width;

        left(ui, pos2(x, y + 39.), "新建会议", 20., true, INK);

        let title = box_at(x, y + 72., width, 39.);
        tile(
            ui,
            title,
            7,
            WHITE,
            if ui.memory(|m| m.has_focus(Id::new("title"))) {
                ACCENT
            } else {
                EDGE
            },
        );
        left(
            ui,
            title.left_center() + vec2(12., 0.),
            "会议名称",
            13.5,
            false,
            INK,
        );
        field(
            ui,
            box_at(x + 81., title.top(), width - 93., 39.),
            "title",
            &mut self.title,
            "输入标题（可选）",
        );
        let project = title.translate(vec2(0., 49.));
        let select = target(ui, project, "choose-project");
        tile(
            ui,
            project,
            7,
            WHITE,
            if select.hovered() { ACCENT } else { EDGE },
        );
        icon(
            ui,
            project.left_center() + vec2(20., 0.),
            "folder",
            15.,
            MUTED,
        );
        clipped(
            ui,
            project.shrink2(vec2(36., 0.)),
            if self.project.is_empty() {
                "选择项目"
            } else {
                &self.project
            },
            13.5,
            false,
            if self.project.is_empty() {
                MUTED
            } else {
                ACCENT
            },
        );
        icon(
            ui,
            project.right_center() - vec2(16., 0.),
            "chevron.down",
            10.,
            MUTED,
        );
        if select.clicked() {
            self.dialog(Dialog::Project(None), String::new());
        }
        let mic_y = y + 188.;
        let bell_y = y + 233.;
        for (cy, name, symbol) in [
            (mic_y, "麦克风", if self.mic { "mic" } else { "mic.slash" }),
            (bell_y, "点名提醒", "bell"),
        ] {
            icon(ui, pos2(x + 8., cy), symbol, 16., MUTED);
            left(ui, pos2(x + 25., cy), name, 14., false, INK);
        }
        if toggle(ui, box_at(x + 93., mic_y - 15., 42., 30.), "mic", self.mic) {
            self.mic = !self.mic;
        }
        let mut lang = self.config.summary_language.min(2);
        let lang_w = if compact { 113. } else { 142. };
        left(
            ui,
            pos2(end - lang_w - 64., mic_y),
            "纪要语言",
            12.5,
            false,
            MUTED,
        );
        segments(
            ui,
            box_at(end - lang_w, mic_y - 17., lang_w, 34.),
            "lang",
            &["自动", "中", "英"],
            &mut lang,
        );
        if lang != self.config.summary_language {
            self.config.summary_language = lang;
            self.save_config(false);
        }
        let enabled = !self.config.alerts_off && !self.config.names.trim().is_empty();
        if toggle(
            ui,
            box_at(x + 93., bell_y - 15., 42., 30.),
            "alert",
            enabled,
        ) {
            if self.config.names.trim().is_empty() {
                self.dialog(Dialog::Names, String::new());
            } else {
                self.config.alerts_off = enabled;
                self.save_config(false);
            }
        }
        let modes = if compact { 141. } else { 174. };
        let mut mode = usize::from(self.config.strong_alert);
        segments(
            ui,
            box_at(end - modes, bell_y - 17., modes, 34.),
            "mode",
            &["静默高亮", "强提醒"],
            &mut mode,
        );
        if mode != usize::from(self.config.strong_alert) {
            self.config.strong_alert = mode == 1;
            self.save_config(false);
        }
        let names = box_at(x + 146., bell_y - 15., width - modes - 154., 30.);
        if names.width() > 51. {
            clipped(
                ui,
                names,
                if self.config.names.is_empty() {
                    "设置名字"
                } else {
                    &self.config.names
                },
                12.,
                false,
                ACCENT,
            );
            if target(ui, names, "names").clicked() {
                self.dialog(Dialog::Names, self.config.names.clone());
            }
        }
        let status = box_at(x, y + 254., width, 27.);
        icon(
            ui,
            status.left_center() + vec2(7., 0.),
            "checkmark.shield",
            13.,
            MUTED,
        );
        let mode = match self.config.live_asr.delay.as_str() {
            "low" => "低延迟",
            "medium" => "均衡",
            _ => "高精度",
        };
        let local_only = self.config.speech.trim().is_empty();
        let message = if local_only {
            "仅本机录音   ·   配置实时转写".to_owned()
        } else {
            format!(
                "豆包 2.0  ·  {mode}    {}",
                if self.mic {
                    "电脑声音与麦克风"
                } else {
                    "仅电脑声音"
                }
            )
        };
        let shortcut = local_only || self.invitation.active() || self.invitation.has_error();
        let mut live = status;
        if shortcut {
            let invite = box_at(status.right() - 102., status.top(), 102., status.height());
            live.max.x = invite.left() - 6.;
            let link = target(ui, invite, "invite-shortcut");
            text(
                ui,
                invite.right_center(),
                Align2::RIGHT_CENTER,
                self.invitation.shortcut(),
                12.5,
                true,
                ACCENT,
            );
            if link.clicked() {
                self.go(Page::Settings);
                self.ui_state.settings = 1;
                self.ui_state.services.pane = settings::Pane::Invite;
                self.invitation.focus();
            }
        }
        let hover = target(ui, live, "services");
        live.min.x += 21.;
        clipped(
            ui,
            live,
            &message,
            12.,
            false,
            if hover.hovered() { ACCENT } else { MUTED },
        );
        if hover.clicked() {
            self.go(Page::Settings);
            self.ui_state.settings = 1;
            self.ui_state.services.pane = if self.invitation.active() {
                settings::Pane::Invite
            } else {
                settings::Pane::Live
            };
        }
        let start = box_at(x, y + 284., width, 44.);
        let hit = target(ui, start, "record");
        let fill = if self.busy {
            MUTED
        } else if hit.is_pointer_button_down_on() {
            PRESS
        } else if hit.hovered() {
            ACCENT_HOVER
        } else {
            ACCENT
        };
        tile(ui, start, 8, fill, CLEAR);
        icon(ui, start.center() - vec2(40., 0.), "waveform", 17., WHITE);
        center(
            ui,
            start.center() + vec2(12., 0.),
            if self.busy {
                "正在处理…"
            } else {
                "开始记录"
            },
            14.5,
            true,
            WHITE,
        );
        if hit.clicked() && !self.busy {
            self.start();
        }
        let row_height = if compact { 92. } else { 105. };
        let mid = r.center().y;
        let figure = if side < 250. { 41. } else { 56. };
        let indent = figure + if side < 250. { 16. } else { 28. };
        line(ui, pos2(right + 6., mid), pos2(r.right() - pad - 6., mid));
        let drop = ui.input(|i| !i.raw.hovered_files.is_empty());
        let chosen = self.window.as_ref().map(|w| w.title.clone());
        for (i, (title, detail, illustration, color)) in [
            ("导入录音", "选择或拖入音频文件", Art::Recording, INK),
            (
                "会议画面",
                chosen.as_deref().unwrap_or(if side < 275. {
                    "选窗口，自动截图"
                } else {
                    "选择窗口，自动捕捉翻页"
                }),
                Art::Slides,
                if chosen.is_some() { ACCENT } else { INK },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let cell = box_at(
                right,
                mid - row_height + row_height * i as f32,
                side,
                row_height,
            );
            let hit = target(ui, cell, ("quick", i));
            if hit.hovered() || (drop && i == 0) {
                tile(
                    ui,
                    cell.shrink2(vec2(0., 3.)),
                    8,
                    if drop && i == 0 { PALE } else { SUBTLE },
                    CLEAR,
                );
            }
            illustration.draw(ui, cell.left_center() + vec2(figure * 0.5 + 6., 0.), figure);
            left(
                ui,
                cell.left_center() + vec2(indent, -12.),
                title,
                15.,
                true,
                if hit.hovered() { ACCENT } else { color },
            );
            clipped(
                ui,
                box_at(
                    right + indent,
                    cell.center().y + 2.,
                    side - indent - 21.,
                    22.,
                ),
                detail,
                if side < 250. { 12. } else { 13. },
                false,
                MUTED,
            );
            icon(
                ui,
                cell.right_center() - vec2(11., 0.),
                "chevron.right",
                13.,
                if hit.hovered() { ACCENT } else { MUTED },
            );
            if chosen.is_some() && i == 1 {
                hit.clone().on_hover_text(detail);
            }
            if hit.clicked() && !self.busy {
                if i == 0 {
                    self.import();
                } else if !screen::permitted() {
                    screen::request();
                    self.last_scan = Instant::now()
                        .checked_sub(Duration::from_secs(5))
                        .unwrap_or_else(Instant::now);
                } else {
                    self.dialog(Dialog::Window, String::new());
                }
                break;
            }
        }
    }

    pub(super) fn library(&mut self, ui: &mut Ui, home: bool) {
        let gutter = if ui.available_width() < 865. { 12 } else { 24 };
        if !home {
            Frame::new()
                .inner_margin(Margin::symmetric(gutter, 0))
                .show(ui, |ui| {
                    ui.visuals_mut().selection.bg_fill = PALE;
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .selectable_label(self.ui_state.project_filter.is_empty(), "全部项目")
                            .clicked()
                        {
                            self.ui_state.project_filter.clear();
                        }
                        for name in self.projects() {
                            if ui
                                .selectable_label(self.ui_state.project_filter == name, &name)
                                .clicked()
                            {
                                self.ui_state.project_filter = name;
                            }
                        }
                        if ui.link("＋ 新建项目").clicked() {
                            self.dialog(Dialog::Project(None), String::new());
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("导入录音").clicked() && !self.busy {
                                self.import();
                            }
                        });
                    });
                });
        }
        let query = self.query.trim().to_lowercase();
        let mut options = Vec::new();
        let mut counts = [0usize; 3];
        for (idx, n) in self.notes.iter().enumerate() {
            if !home
                && !self.ui_state.project_filter.is_empty()
                && self.ui_state.project_filter != n.project
            {
                continue;
            }
            if !query.is_empty()
                && !n.title.to_lowercase().contains(&query)
                && !n.project.to_lowercase().contains(&query)
                && !n
                    .lines
                    .iter()
                    .any(|l| l.text.to_lowercase().contains(&query))
                && !n
                    .points
                    .iter()
                    .any(|p| p.text.to_lowercase().contains(&query))
            {
                continue;
            }
            let state = if n.lines.is_empty() {
                1
            } else if n.points.is_empty() {
                2
            } else {
                0
            };
            counts[0] += 1;
            if state > 0 {
                counts[state] += 1;
            }
            options.push((idx, state));
        }
        let recent = home && query.is_empty();
        let mut next = None;
        let mut archive = None;
        Frame::new()
            .inner_margin(Margin::symmetric(gutter, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let (header, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 41.), egui::Sense::hover());
                left(
                    ui,
                    header.left_center(),
                    if recent {
                        "最近会议"
                    } else if !query.is_empty() {
                        "搜索结果"
                    } else {
                        "全部会议"
                    },
                    17.,
                    true,
                    INK,
                );
                let mut x = header.left() + 88.;
                for (i, filter) in [
                    if recent {
                        "近 8 场".into()
                    } else {
                        format!("全部 {}", counts[0])
                    },
                    format!("转写未完成 {}", counts[1]),
                    format!("待纪要 {}", counts[2]),
                ]
                .iter()
                .enumerate()
                {
                    let w = [68., 110., 85.][i];
                    let pill = box_at(x, header.center().y - 14., w, 28.);
                    let hit = target(ui, pill, ("filter", i));
                    if hit.clicked() {
                        self.ui_state.filter = i;
                    }
                    let active = self.ui_state.filter == i;
                    if active || hit.hovered() {
                        tile(ui, pill, 6, if active { PALE } else { SUBTLE }, CLEAR);
                    }
                    center(
                        ui,
                        pill.center(),
                        filter,
                        12.5,
                        active,
                        if active { ACCENT } else { MUTED },
                    );
                    x += w + 4.;
                }
                if home {
                    let all = box_at(header.right() - 120., header.top(), 120., 41.);
                    text(
                        ui,
                        all.right_center() - vec2(14., 0.),
                        Align2::RIGHT_CENTER,
                        &format!("全部会议 ({})", self.notes.len()),
                        13.,
                        true,
                        ACCENT,
                    );
                    icon(
                        ui,
                        all.right_center() - vec2(4., 0.),
                        "chevron.right",
                        9.,
                        ACCENT,
                    );
                    if target(ui, all, "all").clicked() {
                        self.go(Page::Library);
                        self.ui_state.filter = 0;
                    }
                }
                line(
                    ui,
                    header.left_bottom() + vec2(0., 6.),
                    header.right_bottom() + vec2(0., 6.),
                );
                let mut any = false;
                for &(idx, state) in options
                    .iter()
                    .filter(|(_, s)| self.ui_state.filter == 0 || *s == self.ui_state.filter)
                    .take(if recent && self.ui_state.filter == 0 {
                        8
                    } else {
                        usize::MAX
                    })
                {
                    let n = &self.notes[idx];
                    let (row, _) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 37.), egui::Sense::hover());
                    if !ui.is_rect_visible(row) {
                        any = true;
                        continue;
                    }
                    if any {
                        line(
                            ui,
                            row.left_top() - vec2(0., 6.),
                            row.right_top() - vec2(0., 6.),
                        );
                    }
                    any = true;
                    let end = row.right();
                    let mid = row.center().y;
                    let tag = box_at(end - 404., mid - 14., 100., 28.);
                    let main = Rect::from_min_max(row.min, pos2(tag.left() - 4., row.bottom()));
                    let rowhit = target(ui, main, ("row", idx)).on_hover_text(&n.title);
                    let taghit =
                        target(ui, tag, ("tag", idx)).on_hover_text(if n.project.is_empty() {
                            "加入项目".into()
                        } else {
                            format!("更改项目 · {}", n.project)
                        });
                    let rest = target(
                        ui,
                        Rect::from_min_max(tag.right_top(), row.max),
                        ("more", idx),
                    );
                    if rowhit.hovered() || rest.hovered() {
                        tile(ui, row.expand(3.), 6, SUBTLE, CLEAR);
                    }
                    if (rowhit.clicked() || rest.clicked()) && !self.busy {
                        next = Some(idx);
                    }
                    let mark = row.left_center() + vec2(12., 0.);
                    icon(
                        ui,
                        mark,
                        "waveform",
                        16.,
                        if rowhit.hovered() { ACCENT } else { MUTED },
                    );
                    clipped(
                        ui,
                        box_at(row.left() + 33., row.top(), main.width() - 38., 37.),
                        &n.title,
                        13.5,
                        false,
                        INK,
                    );
                    if taghit.clicked() && !self.busy {
                        archive = Some(idx);
                    }
                    if !n.project.is_empty() || taghit.hovered() || !home {
                        tile(
                            ui,
                            tag,
                            7,
                            if taghit.hovered() { PALE } else { SUBTLE },
                            CLEAR,
                        );
                        clipped(
                            ui,
                            tag.shrink2(vec2(8., 0.)),
                            if n.project.is_empty() {
                                "＋ 加入项目"
                            } else {
                                &n.project
                            },
                            12.,
                            false,
                            MUTED,
                        );
                    }
                    text(
                        ui,
                        pos2(end - 187., mid),
                        Align2::RIGHT_CENTER,
                        &date(n.started, "MM-dd HH:mm"),
                        12.,
                        false,
                        MUTED,
                    );
                    let (name, dot) = match state {
                        1 => ("待转写", Color32::from_rgb(147, 153, 164)),
                        2 => ("待纪要", Color32::from_rgb(210, 142, 37)),
                        _ => ("已完成", ACCENT),
                    };
                    ui.painter().circle_filled(pos2(end - 145., mid), 3.2, dot);
                    left(ui, pos2(end - 135., mid), name, 12., false, MUTED);
                    let color = if rowhit.hovered() || rest.hovered() {
                        ACCENT
                    } else {
                        MUTED
                    };
                    text(
                        ui,
                        pos2(end - 21., mid),
                        Align2::RIGHT_CENTER,
                        "详情",
                        12.5,
                        false,
                        color,
                    );
                    icon(ui, pos2(end - 8., mid), "chevron.right", 12., color);
                }
                if !any {
                    let (empty, _) = ui.allocate_exact_size(
                        vec2(
                            ui.available_width(),
                            if ui.ctx().screen_rect().height() < 665. && recent {
                                101.
                            } else {
                                174.
                            },
                        ),
                        egui::Sense::hover(),
                    );
                    let (title, hint) = if !query.is_empty() {
                        ("没有匹配的会议", "试试其他关键词")
                    } else if self.ui_state.filter != 0 {
                        ("没有待处理的会议", "切换到全部会议查看历史记录")
                    } else {
                        ("还没有会议", "开始记录或导入录音后，在这里回顾会议")
                    };
                    empty_state(
                        ui,
                        empty,
                        if query.is_empty() {
                            Art::Notes
                        } else {
                            Art::Lookup
                        },
                        title,
                        hint,
                    );
                }
            });
        if let Some(i) = next {
            self.open(i);
        }
        if let Some(i) = archive {
            self.dialog(Dialog::Project(Some(i)), String::new());
        }
    }
}
