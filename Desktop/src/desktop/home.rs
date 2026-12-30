use super::*;

impl App {
    pub(crate) fn home(&mut self, ui: &mut Ui) {
        if self.query.trim().is_empty() {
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
    }
    fn hero(&mut self, ui: &mut Ui) {
        use egui_extras::{Size, StripBuilder};
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 268.), egui::Sense::hover());
        let compact = r.width() < 865.;
        let pad = if compact { 16. } else { 24. };
        let side = (r.width() * 0.31).clamp(212., 336.);
        let x = r.left() + pad;
        let end = r.right() - side - 2. * pad;
        let width = end - x;
        let y = r.top();
        tile(ui, r, 18, Color32::from_rgb(245, 249, 255), LINE);
        left(ui, pos2(x, y + 36.), "新建会议", 20., true, INK);
        let mut lang = self.config.summary_language.min(2);
        let lang_w = if compact { 132. } else { 162. };
        left(
            ui,
            pos2(end - lang_w - 63., y + 36.),
            "纪要语言",
            12.5,
            false,
            MUTED,
        );
        segments(
            ui,
            box_at(end - lang_w, y + 19., lang_w, 34.),
            "lang",
            &["自动", "中文", "英文"],
            &mut lang,
        );
        if lang != self.config.summary_language {
            self.config.summary_language = lang;
            self.save_config(false);
        }
        let project_width = (width * 0.36).clamp(142., 210.);
        let project = box_at(end - project_width, y + 67., project_width, 42.);
        let title = box_at(x, project.top(), width - project_width - 10., 42.);
        tile(
            ui,
            title,
            10,
            WHITE,
            if ui.memory(|m| m.has_focus(Id::new("title"))) {
                ACCENT
            } else {
                EDGE
            },
        );
        field(
            ui,
            title.shrink2(vec2(13., 0.)),
            "title",
            &mut self.title,
            "会议名称（可选）",
        );
        let select = target(ui, project, "choose-project");
        let name = if self.project.is_empty() {
            "选择项目"
        } else {
            &self.project
        };
        select.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
        tile(
            ui,
            project,
            10,
            WHITE,
            if select.hovered() || select.has_focus() {
                ACCENT
            } else {
                EDGE
            },
        );
        icon(
            ui,
            project.left_center() + vec2(19., 0.),
            "folder",
            16.,
            MUTED,
        );
        clipped(
            ui,
            project.shrink2(vec2(33., 0.)),
            name,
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
            11.,
            MUTED,
        );
        if select
            .on_hover_text("选择项目，同时使用该项目的词典")
            .clicked()
        {
            self.dialog(Dialog::Project(None), String::new());
        }

        let local = self.config.speech.trim().is_empty();
        let mic_y = y + 135.;
        let bell_y = y + 177.;
        let enabled = !local && !self.config.alerts_off && !self.config.names.trim().is_empty();
        for (is_mic, cy, label, symbol, state) in [
            (
                true,
                mic_y,
                "麦克风",
                if self.mic { "mic" } else { "mic.slash" },
                self.mic,
            ),
            (false, bell_y, "点名提醒", "bell", enabled),
        ] {
            icon(
                ui,
                pos2(x + 9., cy),
                symbol,
                16.,
                if state { ACCENT } else { MUTED },
            );
            left(ui, pos2(x + 26., cy), label, 14., false, INK);
            if !is_mic && local {
                let route = target(ui, box_at(x, cy - 18., 250., 36.), "setup-alerts");
                route.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "开启实时转写")
                });
                left(ui, pos2(x + 148., cy), "开启实时转写", 13., false, ACCENT);
                icon(ui, pos2(x + 237., cy), "chevron.right", 11., ACCENT);
                if route.on_hover_text("转写时听到你的名字就会提醒").clicked() {
                    self.model_settings(settings::Pane::Live);
                }
                continue;
            }
            if row_toggle(
                ui,
                box_at(x, cy - 18., 136., 36.),
                pos2(x + 114., cy),
                label,
                state,
            ) {
                if is_mic {
                    self.mic = !self.mic;
                } else if self.config.names.trim().is_empty() {
                    self.dialog(Dialog::Names, String::new());
                } else {
                    self.config.alerts_off = enabled;
                    self.save_config(false);
                }
            }
        }
        left(
            ui,
            pos2(x + 148., mic_y),
            if self.mic {
                "同时录制电脑声音和麦克风"
            } else {
                "只录制电脑声音"
            },
            13.,
            false,
            MUTED,
        );
        if !local {
            let modes = if compact { 139. } else { 160. };
            let names = if self.config.names.is_empty() {
                "设置名字"
            } else {
                &self.config.names
            };
            let bound = width - 150. - if enabled { modes } else { 0. };
            let name_width = ui
                .painter()
                .layout_no_wrap(names.into(), font(13., false), ACCENT)
                .size()
                .x
                + 12.;
            let name_area = box_at(x + 143., bell_y - 16., bound.min(name_width), 32.);
            let edit = target(ui, name_area, "names");
            edit.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    format!("修改提醒名字 {names}"),
                )
            });
            clipped(
                ui,
                name_area.shrink2(vec2(5., 0.)),
                names,
                13.,
                false,
                ACCENT,
            );
            if edit
                .on_hover_text(format!("编辑点名提醒 · {names}"))
                .clicked()
            {
                self.dialog(Dialog::Names, self.config.names.clone());
            }
            if enabled {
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
            }
        }
        let start = box_at(x, y + 207., if compact { 134. } else { 170. }, 42.);
        let shortcut = local || self.invitation.active() || self.invitation.has_error();
        if self.busy {
            let mut busy = child(ui, box_at(x, start.top() + 4., width, 36.), "busy-home");
            loading(&mut busy, "正在处理录音");
        } else {
            let hit = target(ui, start, "record");
            let caption = if local {
                "开始录音"
            } else {
                "开始记录"
            };
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, caption));
            tile(
                ui,
                start,
                11,
                if hit.is_pointer_button_down_on() {
                    PRESS
                } else if hit.hovered() {
                    ACCENT_HOVER
                } else {
                    ACCENT
                },
                CLEAR,
            );
            icon(ui, start.center() - vec2(41., 0.), "waveform", 18., WHITE);
            center(
                ui,
                start.center() + vec2(12., 0.),
                caption,
                15.,
                true,
                WHITE,
            );
            if hit
                .on_hover_text(if local {
                    "录音保存在本机，未开启实时转写"
                } else {
                    "开始录音和实时转写"
                })
                .clicked()
            {
                self.start();
                return;
            }
        }
        if !self.busy {
            if !local || self.invitation.active() {
                let mode = match self.config.live_asr.delay.as_str() {
                    "low" => "低延迟",
                    "medium" => "均衡",
                    _ => "高精度",
                };
                let status = if self.invitation.active() {
                    self.invitation.shortcut().to_string()
                } else {
                    format!("豆包转写 · {mode}")
                };
                let link = box_at(
                    start.right() + 9.,
                    start.top(),
                    if local { 113. } else { 142. },
                    42.,
                );
                let hit = target(ui, link, "speech-settings");
                hit.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &status)
                });
                let c = if hit.hovered() || local {
                    ACCENT
                } else {
                    MUTED
                };
                left(
                    ui,
                    link.left_center() + vec2(7., 0.),
                    &status,
                    12.5,
                    false,
                    c,
                );
                icon(
                    ui,
                    link.right_center() - vec2(16., 0.),
                    "chevron.right",
                    10.,
                    c,
                );
                if hit
                    .on_hover_text(if self.invitation.active() {
                        "管理邀请码"
                    } else {
                        "查看实时转写设置"
                    })
                    .clicked()
                {
                    self.model_settings(settings::Pane::Live);
                }
            }
            if shortcut && !self.invitation.active() {
                let invite = box_at(end - 100., start.top(), 100., 42.);
                let caption = self.invitation.shortcut();
                let hit = target(ui, invite, "invite-shortcut");
                hit.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, caption)
                });
                text(
                    ui,
                    invite.right_center(),
                    Align2::RIGHT_CENTER,
                    caption,
                    12.5,
                    true,
                    ACCENT,
                );
                if hit.clicked() {
                    self.model_settings(settings::Pane::Invite);
                }
            }
        }

        let mut quick = child(
            ui,
            box_at(r.right() - pad - side, y + 20., side, r.height() - 40.),
            "quick-actions",
        );
        quick.spacing_mut().item_spacing.y = 12.;
        let drop = !self.busy && ui.input(|i| !i.raw.hovered_files.is_empty());
        let mut import = false;
        let mut window = false;
        quick.add_enabled_ui(!self.busy, |ui| {
            StripBuilder::new(ui)
                .sizes(Size::remainder(), 2)
                .vertical(|mut strip| {
                    strip.cell(|ui| {
                        import = illustrated_action(
                            ui,
                            ui.max_rect(),
                            Art::Recording,
                            if drop {
                                "松开导入录音"
                            } else {
                                "导入录音"
                            },
                            if compact {
                                "选择或拖入文件"
                            } else {
                                "选择或拖入音频、视频"
                            },
                            drop,
                        )
                        .clicked();
                    });
                    strip.cell(|ui| {
                        let chosen = self.window.as_ref().map(|w| w.title.as_str());
                        window = illustrated_action(
                            ui,
                            ui.max_rect(),
                            Art::Slides,
                            if chosen.is_some() {
                                "更换会议画面"
                            } else {
                                "会议画面"
                            },
                            chosen.unwrap_or(if compact {
                                "选窗口，自动截图"
                            } else {
                                "选择窗口，自动捕捉翻页"
                            }),
                            chosen.is_some(),
                        )
                        .clicked();
                    });
                });
        });
        if import {
            self.import_recording(None);
        }
        if window {
            self.pick_window();
        }
    }
    pub(super) fn pick_window(&mut self) {
        if !screen::permitted() {
            screen::request();
        }
        if screen::permitted() {
            self.dialog(Dialog::Window, String::new());
        } else {
            self.status = "需要屏幕录制权限。允许后，再次选择会议窗口。".into();
        }
    }
    pub(super) fn model_settings(&mut self, pane: settings::Pane) {
        if self.page == Page::Meeting {
            self.ui_state.services.reset_editor();
            self.ui_state.meeting_settings = true;
            self.player = None;
            self.ui_state.excerpt = None;
        } else if self.page != Page::Settings {
            let previous = self.page;
            self.flush();
            self.ui_state.services.reset_editor();
            self.ui_state.return_from_settings = Some(previous);
            self.page = Page::Settings;
            self.ui_state.dialog = None;
            self.ui_state.dict.voice_opened = false;
            self.status.clear();
        } else {
            self.ui_state.services.reset_editor();
        }
        self.ui_state.settings = 1;
        self.ui_state.services.pane = if self.invitation.active() {
            settings::Pane::Invite
        } else {
            pane
        };
        if self.ui_state.services.pane == settings::Pane::Invite {
            self.invitation.focus();
        }
    }

    pub(super) fn import_recording(&mut self, dropped: Option<std::path::PathBuf>) {
        if self.busy || self.ui_state.dialog.is_some() {
            return;
        }
        if let Some(path) = &dropped {
            let ext = path
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or_default();
            if !RECORDING_FORMATS
                .iter()
                .any(|v| ext.eq_ignore_ascii_case(v))
            {
                self.status = "请选择音频或视频文件，例如 MP3、M4A 或 MP4。".into();
                return;
            }
        }
        if !self.config.can_import() {
            self.dialog(Dialog::ImportSetup, String::new());
        } else if let Some(path) = dropped {
            self.import_file(path);
        } else {
            self.import();
        }
    }
    pub(super) fn library(&mut self, ui: &mut Ui, home: bool) {
        if matches!(self.page, Page::Home | Page::Library)
            && self.ui_state.dialog.is_none()
            && !self.busy
        {
            let files = ui.input(|i| i.raw.dropped_files.clone());
            if files.len() > 1 {
                self.status = "请一次导入一个录音文件。".into();
            } else if let Some(path) = files.first().and_then(|f| f.path.clone()) {
                self.import_recording(Some(path));
            }
        }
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
            let hit_line = if query.is_empty() {
                None
            } else {
                let line = n
                    .lines
                    .iter()
                    .position(|l| l.text.to_lowercase().contains(&query));
                if line.is_none()
                    && !n.title.to_lowercase().contains(&query)
                    && !n.project.to_lowercase().contains(&query)
                    && !n.points.iter().any(|p| {
                        p.text.to_lowercase().contains(&query)
                            || p.section.to_lowercase().contains(&query)
                    })
                {
                    continue;
                }
                line
            };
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
            options.push((idx, state, hit_line));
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
                let mut x = header.left();
                if recent || !query.is_empty() {
                    left(
                        ui,
                        header.left_center(),
                        if recent {
                            "最近会议"
                        } else {
                            "搜索结果"
                        },
                        17.,
                        true,
                        INK,
                    );
                    x += 88.;
                }
                let filters = [
                    format!("全部 {}", counts[0]),
                    format!("待转写 {}", counts[1]),
                    format!("待纪要 {}", counts[2]),
                ];
                for (i, filter) in filters.iter().enumerate() {
                    if (recent && i == 0)
                        || (counts[i] == 0 && self.ui_state.filter != i)
                        || (counts[1] + counts[2] == 0 && self.ui_state.filter == 0)
                    {
                        continue;
                    }
                    let w = [74., 86., 86.][i];
                    let pill = box_at(x, header.center().y - 14., w, 28.);
                    let hit = target(ui, pill, ("filter", i));
                    hit.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            true,
                            self.ui_state.filter == i,
                            filter,
                        )
                    });
                    if hit.clicked() {
                        self.ui_state.filter = if recent && self.ui_state.filter == i {
                            0
                        } else {
                            i
                        };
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
                if recent && self.notes.len() > 8 {
                    let all = box_at(header.right() - 120., header.top(), 120., 41.);
                    text(
                        ui,
                        all.right_center() - vec2(14., 0.),
                        Align2::RIGHT_CENTER,
                        "查看全部",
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
                    let hit = target(ui, all, "all");
                    hit.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "查看全部会议")
                    });
                    if hit.clicked() {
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
                for &(idx, state, hit_line) in options
                    .iter()
                    .filter(|(_, s, _)| self.ui_state.filter == 0 || *s == self.ui_state.filter)
                    .take(if recent && self.ui_state.filter == 0 {
                        8
                    } else {
                        usize::MAX
                    })
                {
                    let n = &self.notes[idx];
                    let matched = hit_line.map(|i| &n.lines[i]);
                    let height = if matched.is_some() { 62. } else { 44. };
                    let (row, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), height),
                        egui::Sense::hover(),
                    );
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
                    let mid = row.center().y;
                    let end = row.right();
                    let compact = row.width() < 815.;
                    let date_r = end - if compact { 156. } else { 176. };
                    let show_project = !n.project.is_empty();
                    let tag = box_at(date_r - 224., mid - 14., 107., 28.);
                    let main_end = if show_project {
                        tag.left() - 8.
                    } else {
                        date_r - 113.
                    };
                    let main = Rect::from_min_max(row.min, pos2(main_end, row.bottom()));
                    let side = box_at(end - 83., mid - 16., 83., 32.);
                    let (name, dot, action) = match state {
                        1 => ("待转写", MUTED, "查看录音"),
                        2 => ("待纪要", Color32::from_rgb(189, 119, 22), "查看转写"),
                        _ => ("已完成", ACCENT, "查看纪要"),
                    };
                    let action = if matched.is_some() {
                        "查看原话"
                    } else {
                        action
                    };
                    let view = target(ui, row, ("open-meeting", &n.id)).on_hover_text(&n.title);
                    view.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            !self.busy,
                            format!("{action} {}", n.title),
                        )
                    });
                    let hot = view.hovered() || view.has_focus();
                    if hot {
                        tile(ui, row.expand2(vec2(5., 3.)), 9, SUBTLE, CLEAR);
                    }
                    if view.clicked()
                        && !self.busy
                        && !(show_project
                            && view.interact_pointer_pos().is_some_and(|p| tag.contains(p)))
                    {
                        next = Some((idx, state, matched.map(|l| l.id.clone())));
                    }
                    let mark = row.left_center() + vec2(14., 0.);
                    tile(
                        ui,
                        Rect::from_center_size(mark, vec2(31., 31.)),
                        9,
                        if hot { PALE } else { SUBTLE },
                        CLEAR,
                    );
                    icon(
                        ui,
                        mark,
                        if state == 0 { "doc.text" } else { "waveform" },
                        16.,
                        if hot { ACCENT } else { MUTED },
                    );
                    let title_x = row.left() + 42.;
                    let title_w = main.right() - title_x;
                    clipped(
                        ui,
                        box_at(
                            title_x,
                            mid - if matched.is_some() { 23. } else { 12. },
                            title_w,
                            24.,
                        ),
                        &n.title,
                        14.,
                        true,
                        INK,
                    );
                    if let Some(l) = matched {
                        let snippet = match_excerpt(&l.text, &query);
                        let snippet = format!(
                            "{}   {}   {}",
                            stamp(l.start),
                            n.speaker(&l.speaker),
                            snippet
                        );
                        clipped(
                            ui,
                            box_at(title_x, mid + 2., title_w, 22.),
                            &snippet,
                            12.5,
                            false,
                            MUTED,
                        );
                    }
                    if show_project {
                        let change = target(ui, tag, ("tag", &n.id))
                            .on_hover_text(format!("更改项目 · {}", n.project));
                        change.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                !self.busy,
                                format!("更改项目 {}", n.project),
                            )
                        });
                        if change.clicked() && !self.busy {
                            archive = Some(idx);
                        }
                        tile(
                            ui,
                            tag,
                            7,
                            if change.hovered() { PALE } else { SUBTLE },
                            CLEAR,
                        );
                        clipped(ui, tag.shrink2(vec2(8., 0.)), &n.project, 12., false, MUTED);
                    }
                    text(
                        ui,
                        pos2(date_r, mid),
                        Align2::RIGHT_CENTER,
                        &date(n.started, "MM-dd HH:mm"),
                        12.5,
                        false,
                        MUTED,
                    );
                    ui.painter().circle_filled(
                        pos2(date_r + if compact { 13. } else { 24. }, mid),
                        3.,
                        dot,
                    );
                    left(
                        ui,
                        pos2(date_r + if compact { 21. } else { 33. }, mid),
                        name,
                        12.,
                        false,
                        MUTED,
                    );
                    let c = if hot { ACCENT } else { MUTED };
                    if matched.is_some() || hot {
                        text(
                            ui,
                            side.right_center() - vec2(17., 0.),
                            Align2::RIGHT_CENTER,
                            action,
                            12.5,
                            false,
                            c,
                        );
                    }
                    icon(
                        ui,
                        side.right_center() - vec2(6., 0.),
                        "chevron.right",
                        11.,
                        c,
                    );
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
                    let (title, hint) = if self.ui_state.filter != 0 {
                        ("没有符合筛选条件的会议", "")
                    } else if !query.is_empty() {
                        ("没有匹配的会议", "试试其他关键词")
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
                    if self.ui_state.filter != 0 || !query.is_empty() {
                        ui.vertical_centered(|ui| {
                            if ui
                                .button(if self.ui_state.filter != 0 {
                                    "清除筛选"
                                } else {
                                    "清空搜索"
                                })
                                .clicked()
                            {
                                if self.ui_state.filter != 0 {
                                    self.ui_state.filter = 0;
                                } else {
                                    self.query.clear();
                                    self.ui_state.search_focus = true;
                                }
                            }
                        });
                    }
                }
            });
        if let Some((i, state, jump)) = next {
            self.open(i);
            if jump.is_some() || state != 0 {
                self.tab = 1;
                self.ui_state.search_result = jump.clone();
                self.ui_state.chat.jump = jump;
            }
        }
        if let Some(i) = archive {
            self.dialog(Dialog::Project(Some(i)), String::new());
        }
    }
}

// Find the prefix in Unicode characters, not bytes. Lowercasing can expand a character.
fn match_excerpt(text: &str, query: &str) -> String {
    let lower = text.to_lowercase();
    let offset = lower.find(query).unwrap_or(0);
    let skip = lower[..offset].chars().count().saturating_sub(9);
    let mut out = if skip > 0 {
        String::from("…")
    } else {
        String::new()
    };
    out.extend(
        text.chars()
            .skip(skip)
            .take(110)
            .map(|c| if c.is_whitespace() { ' ' } else { c }),
    );
    out
}
