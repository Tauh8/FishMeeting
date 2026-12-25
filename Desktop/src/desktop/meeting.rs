use super::*;

fn action(ui: &mut Ui, r: Rect, symbol: &str, title: &str, selected: bool) -> bool {
    let hit = target(ui, r, ("action", symbol));
    let color = if selected || hit.hovered() {
        ACCENT
    } else {
        INK
    };
    if selected || hit.hovered() {
        tile(ui, r, 7, if selected { PALE } else { HOVER }, CLEAR);
    }
    icon(ui, r.left_center() + vec2(18., 0.), symbol, 15., color);
    left(
        ui,
        r.left_center() + vec2(33., 0.),
        title,
        13.,
        selected,
        color,
    );
    hit.clicked()
}
impl App {
    pub(super) fn detail(&mut self, ui: &mut Ui, area: Rect) {
        let i = self.selected;
        let live = self.stop.is_some();
        let x = area.left() + 23.;
        let right = area.right() - 20.;
        let tight = area.width() < 925.;
        if let Some(player) = self.player.take_if(|p| p.finished()) {
            if let Some(error) = player.failure() {
                if let Some(excerpt) = self.ui_state.excerpt.as_mut() {
                    excerpt.error = Some(error.to_owned());
                } else {
                    self.status = format!("无法回听录音：{error}");
                }
            }
        }
        tile(ui, area, 0, WHITE, CLEAR);
        let header = box_at(area.min.x, 0., area.width(), TOP);
        line(ui, header.left_bottom(), header.right_bottom());
        if live {
            clipped(
                ui,
                box_at(x, 10., right - x - 508., 36.),
                &self.notes[i].title,
                16.,
                true,
                INK,
            );
            if target(ui, box_at(x, 10., right - x - 508., 36.), "rename-live")
                .on_hover_text("修改会议名称")
                .clicked()
            {
                self.dialog(Dialog::Rename, self.notes[i].title.clone());
            }
            let paused = self.clock.is_paused();
            if action(
                ui,
                box_at(right - 501., 11., 80., 34.),
                if paused { "play.fill" } else { "pause.fill" },
                if paused { "继续" } else { "暂停" },
                paused,
            ) && !self.stopping
            {
                self.clock.set(!paused);
                self.watches.barrier(self.clock.elapsed());
                self.minutes.invalidate();
                self.alert.clear();
                self.drafts = Default::default();
                self.level = 0.;
            }
            let end = box_at(right - 98., 11., 98., 34.);
            tile(ui, end, 10, ACCENT, CLEAR);
            center(
                ui,
                end.center(),
                if self.stopping {
                    "保存中…"
                } else {
                    "结束会议"
                },
                14.,
                true,
                WHITE,
            );
            if target(ui, end, "end-session").clicked() && !self.stopping {
                if let Some(stop) = self.stop.as_ref() {
                    stop.store(true, Ordering::Release);
                    self.stopping = true;
                }
            }
        } else {
            let back = box_at(x - 12., 11., 94., 34.);
            let prev = self.ui_state.previous;
            if action(
                ui,
                back,
                "chevron.left",
                if prev == Page::Home {
                    "首页"
                } else if prev == Page::Dictionary {
                    "词典"
                } else if prev == Page::Tasks {
                    "待办"
                } else {
                    "会议库"
                },
                false,
            ) && !self.busy
            {
                self.go(if prev == Page::Meeting {
                    Page::Library
                } else {
                    prev
                });
                return;
            }
            let project = &self.notes[i].project;
            let crumb = box_at(x + 87., 11., (right - x - 524.).clamp(130., 295.), 34.);
            let hit = target(ui, crumb, "project-crumb");
            icon(
                ui,
                crumb.left_center() + vec2(9., 0.),
                "folder",
                15.,
                ACCENT,
            );
            clipped(
                ui,
                box_at(crumb.left() + 25., 11., crumb.width() - 27., 34.),
                if project.is_empty() {
                    "加入项目"
                } else {
                    project
                },
                13.,
                true,
                if hit.hovered() { ACCENT } else { MUTED },
            );
            if hit.clicked() {
                self.dialog(Dialog::Project(Some(i)), String::new());
            }
            let playing = self.player.is_some();
            if action(
                ui,
                box_at(right - 96., 11., 96., 34.),
                if playing { "stop.fill" } else { "play.fill" },
                if playing { "停止播放" } else { "听录音" },
                false,
            ) {
                if playing {
                    self.player = None;
                } else if let Err(e) = self.play(0., false, None) {
                    self.status = e.to_string();
                }
            }
        }
        if action(
            ui,
            box_at(right - 203., 11., 96., 34.),
            "bubble.left.and.bubble.right",
            "问助手",
            self.ui_state.assistant,
        ) {
            self.ui_state.assistant = !self.ui_state.assistant;
        }
        if action(
            ui,
            box_at(right - 304., 11., 94., 34.),
            "iphone",
            if self.share.is_some() {
                "共享中"
            } else {
                "连接手机"
            },
            self.share.is_some(),
        ) {
            self.dialog(Dialog::Phone, String::new());
        }
        if self.busy {
            let mut busy = child(ui, box_at(right - 415., 11., 105., 34.), "wait");
            busy.horizontal(|ui| {
                ui.spinner();
                ui.label(label("整理中", 13., false, MUTED));
            });
        } else if action(
            ui,
            box_at(right - 416., 11., 105., 34.),
            "doc.text",
            if self.notes[i].points.is_empty() {
                "生成纪要"
            } else {
                "重新生成"
            },
            false,
        ) {
            if self.config.key.is_empty() && !live {
                self.go(Page::Settings);
                self.ui_state.settings = 1;
                return;
            }
            self.ai(String::new());
        }
        let y = TOP + self.notice(ui, area, TOP);
        // The outline lives inside the document. Switching tabs must not
        // recenter the title, tab targets, or trailing actions.
        let top = y + if live { 137. } else { 104. };
        let assistant_width = if !self.ui_state.assistant {
            0.
        } else if self.ui_state.chat.expanded {
            (area.width() * 0.53).clamp(370., 740.)
        } else if tight {
            326.
        } else {
            (area.width() * 0.339).clamp(350., 430.)
        };
        let right_edge = area.right() - assistant_width;
        let has_outline =
            !self.ui_state.assistant && area.width() >= 1040. && self.notes[i].points.len() >= 3;
        let page_width = if has_outline { 1110. } else { 900. };
        let inset = if tight {
            18.
        } else {
            ((right_edge - area.left() - page_width) * 0.5).max(32.)
        };
        let body_x = area.left() + inset;
        let width = right_edge - inset - body_x;
        if live {
            let hero = box_at(area.left(), y, area.width(), 137.);
            tile(ui, hero, 0, SUBTLE, CLEAR);
            icon(ui, pos2(x + 7., y + 25.), "waveform", 15., ACCENT);
            left(ui, pos2(x + 24., y + 25.), "当前正在聊", 13., true, ACCENT);
            let state = if self.stopping {
                "正在保存"
            } else if self.clock.is_paused() {
                "已暂停"
            } else if self.level < 0. {
                "正在启动"
            } else if self.level == 0. {
                "暂无声音"
            } else {
                "录音中"
            };
            text(
                ui,
                pos2(right, y + 25.),
                Align2::RIGHT_CENTER,
                state,
                12.,
                true,
                MUTED,
            );
            let note = &self.notes[i];
            let last = if !self.minutes.preview.is_empty() {
                self.minutes.preview.as_str()
            } else {
                note.points
                    .last()
                    .map(|p| p.text.as_str())
                    .or_else(|| note.lines.last().map(|l| l.text.as_str()))
                    .unwrap_or(if self.config.speech.is_empty() {
                        "正在本机录音"
                    } else {
                        "等待第一段发言…"
                    })
            };
            let mut preview = child(ui, box_at(x, y + 44., right - x, 78.), "latest");
            preview
                .add(egui::Label::new(label(last, 18., true, INK).line_height(Some(25.))).wrap());
            if let Some(l) = note.lines.last().filter(|_| !note.points.is_empty()) {
                preview.add(
                    egui::Label::new(label(
                        &format!(
                            "{}    {}    {}",
                            stamp(l.start),
                            note.speaker(&l.speaker),
                            l.text
                        ),
                        13.5,
                        false,
                        MUTED,
                    ))
                    .truncate(),
                );
            }
        } else {
            let mut title = child(
                ui,
                box_at(body_x, y + 19., area.width() - inset * 2., 106.),
                "meeting-title",
            );
            let response =
                title.add(egui::Label::new(label(&self.notes[i].title, 24., true, INK)).truncate());
            if response
                .interact(egui::Sense::click())
                .on_hover_text("修改会议名称")
                .clicked()
            {
                self.dialog(Dialog::Rename, self.notes[i].title.clone());
            }
            let n = &self.notes[i];
            let info_y = y + 78.;
            let people = n
                .lines
                .iter()
                .map(|l| n.speaker(&l.speaker))
                .collect::<std::collections::HashSet<_>>()
                .len();
            let mut pos = body_x;
            for (symbol, value) in [
                ("calendar", date(n.started, "MM-dd  HH:mm")),
                ("person.2", format!("{people} 位发言人")),
                ("waveform", format!("{} 段发言", n.lines.len())),
            ] {
                icon(ui, pos2(pos + 8., info_y), symbol, 14., MUTED);
                pos = left(ui, pos2(pos + 22., info_y), &value, 13., false, MUTED).right() + 22.;
            }
        }
        let body = Rect::from_min_max(pos2(area.left(), top), area.max);
        if assistant_width > 0. {
            self.assistant_panel(ui, box_at(right_edge, top, assistant_width, body.height()));
        }
        let compact = width < 475.;
        let mut tx = body_x;
        for (index, name) in [(0, "会议纪要"), (1, "完整转写"), (4, "会议画面")] {
            let rect = box_at(tx, top, 62., 43.);
            let hit = target(ui, rect, ("meeting-tab", index));
            if hit.clicked() {
                self.tab = index;
            }
            let active = self.tab == index;
            center(
                ui,
                rect.center(),
                name,
                14.,
                active,
                if active || hit.hovered() {
                    ACCENT
                } else {
                    MUTED
                },
            );
            if active {
                tile(ui, box_at(tx + 3., top + 41., 56., 2.), 1, ACCENT, CLEAR);
            }
            tx += if compact {
                65.
            } else if tight {
                78.
            } else {
                92.
            };
        }
        line(
            ui,
            pos2(area.left(), top + 44.),
            pos2(right_edge, top + 44.),
        );
        let content = match self.tab {
            0 => Some(crate::export::Content::Minutes),
            1 => Some(crate::export::Content::Transcript),
            _ => None,
        }
        .filter(|kind| kind.available(&self.notes[i]));
        let show_export = !live && content.is_some();
        let end = body_x + width;
        let export_width = if show_export { 80. } else { 0. };
        let copy_right = end - export_width;
        let show_tools = !live && width >= 625.;
        if show_tools && self.tab != 4 {
            let tools = box_at(copy_right - 340., top + 4., 240., 34.);
            let mut controls = child(ui, tools, "document-actions");
            controls.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().button_padding = vec2(9., 6.);
                ui.visuals_mut().button_frame = false;
                if self.tab == 1 {
                    self.transcribe_button(ui, i);
                } else if !self.notes[i].points.is_empty() {
                    self.reader.controls(
                        ui,
                        &self.notes[i],
                        &self.config,
                        &self.tx,
                        &mut self.player,
                    );
                }
            });
        }
        if let Some(content) = content {
            if show_export {
                self.export_menu(ui, box_at(end - 76., top + 4., 76., 34.), i, content);
            }
            let copy_text = if self.tab == 0 {
                "复制纪要"
            } else {
                "复制原文"
            };
            let copy = if compact {
                width >= 308.
                    && glyph(
                        ui,
                        pos2(copy_right - 17., top + 21.),
                        "doc.on.doc",
                        copy_text,
                        false,
                    )
            } else {
                action(
                    ui,
                    box_at(copy_right - 90., top + 4., 90., 34.),
                    "doc.on.doc",
                    copy_text,
                    false,
                )
            };
            if copy {
                let n = &self.notes[i];
                let text = if self.tab == 1 {
                    n.transcript()
                } else {
                    format!("# {}\n{}", n.title, minutes::document::markdown(n))
                };
                ui.ctx().copy_text(text);
                self.status = "已复制".into();
            }
        }
        let height = (body.height() - 48.).max(1.);
        let side = has_outline && self.tab == 0;
        let mut sidebar = side.then(|| {
            child(
                ui,
                box_at(body_x + width - 226., top + 46., 226., height),
                "meeting-outline",
            )
        });
        let mut doc = child(
            ui,
            box_at(
                body_x,
                top + 46.,
                if side { width - 260. } else { width },
                height,
            ),
            "document",
        );
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt((&self.notes[i].id, self.tab))
            .show(&mut doc, |ui| {
                ui.add_space(14.);
                match self.tab {
                    1 => {
                        if !show_tools {
                            self.transcribe_button(ui, i);
                        }
                        self.transcription(ui, i)
                    }
                    4 => {
                        if self.notes[i].photos.is_empty() {
                            placeholder(
                                ui,
                                Art::Slides,
                                "暂无会议画面",
                                if live && self.window.is_some() {
                                    "检测到翻页后，截图会显示在这里"
                                } else {
                                    "开始记录前，在首页选择会议窗口"
                                },
                            );
                        }
                        let photos = &self.notes[i].photos;
                        let indices = if live {
                            (0..photos.len()).rev().collect::<Vec<_>>()
                        } else {
                            (0..photos.len()).collect()
                        };
                        self.images.grid(ui, photos, &indices, false);
                    }
                    _ => {
                        let n = &mut self.notes[i];
                        if !n.active && !n.points.is_empty() && !show_tools {
                            ui.horizontal_wrapped(|ui| {
                                self.reader.controls(
                                    ui,
                                    n,
                                    &self.config,
                                    &self.tx,
                                    &mut self.player,
                                );
                            });
                        }
                        if n.points.is_empty() {
                            let (title, hint) = if self.busy {
                                ("正在整理纪要", "稍后可在这里查看结论和行动项")
                            } else if live && self.config.speech.is_empty() {
                                ("正在本机录音", "会后可在「完整转写」中转写录音")
                            } else if live && self.config.key.is_empty() {
                                ("尚未配置纪要模型", "会后可在「模型与服务」中设置")
                            } else if live {
                                ("等待第一段纪要", "讨论开始后，关键内容会在这里更新")
                            } else if n.lines.is_empty() {
                                ("还没有纪要", "先在「完整转写」里转写录音")
                            } else {
                                ("还没有纪要", "点击「生成纪要」整理本场发言")
                            };
                            if n.tasks.is_empty() {
                                placeholder(ui, Art::Notes, title, hint);
                            }
                        }
                        if !n.points.is_empty() || !n.tasks.is_empty() || !n.photos.is_empty() {
                            self.minutes_document(ui, i, sidebar.as_mut());
                        }
                    }
                }
            });
        self.show_excerpt(ui.ctx(), i);
        self.images.preview(ui.ctx(), &self.notes[i].photos);
    }

    fn transcribe_button(&mut self, ui: &mut Ui, i: usize) {
        if !self.notes[i].active && !self.busy {
            let caption = if self.notes[i].lines.is_empty() {
                "用录音转写"
            } else {
                "重新转写"
            };
            if ui.button(label(caption, 13., false, ACCENT)).clicked() {
                self.ui_state.tracks = recording::tracks(&self.notes[i].id);
                self.dialog(Dialog::Transcribe, String::new());
            }
        }
    }
    fn transcription(&mut self, ui: &mut Ui, i: usize) {
        let n = &mut self.notes[i];
        if n.lines.is_empty() && self.drafts.iter().all(String::is_empty) {
            let (title, hint) = if !n.active {
                ("暂无转写内容", "点击「用录音转写」识别本场发言")
            } else if self.config.speech.is_empty() {
                ("正在本机录音", "结束后可用录音转写")
            } else {
                ("等待第一段发言", "转写内容会按发言人排列")
            };
            placeholder(ui, Art::Recording, title, hint);
        }
        for s in self.drafts.iter().filter(|s| !s.is_empty()) {
            ui.colored_label(MUTED, s);
        }
        let mut play = None;
        let mut rename = None;
        let count = n.lines.len();
        for index in 0..count {
            let l = &n.lines[if n.active { count - 1 - index } else { index }];
            let name = n.speaker(&l.speaker);
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 24.;
                if ui
                    .link(label(name, 13.5, true, ACCENT))
                    .on_hover_text("指定说话人")
                    .clicked()
                {
                    rename = Some((l.speaker.clone(), name.to_owned(), l.clone()));
                }
                if n.active && self.clock.elapsed() <= l.end + 2. {
                    ui.label(label(&stamp(l.start), 12., false, MUTED));
                } else {
                    let (time, hit) = ui.allocate_exact_size(vec2(88., 24.), egui::Sense::click());
                    let hit = hit
                        .on_hover_text("回听这句话")
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let color = if hit.hovered() || hit.has_focus() {
                        ACCENT
                    } else {
                        MUTED
                    };
                    tile(
                        ui,
                        time,
                        6,
                        if hit.hovered() || hit.has_focus() {
                            PALE
                        } else {
                            SUBTLE
                        },
                        CLEAR,
                    );
                    icon(
                        ui,
                        time.left_center() + vec2(13., 0.),
                        "play.fill",
                        11.,
                        color,
                    );
                    left(
                        ui,
                        time.left_center() + vec2(24., 0.),
                        &stamp(l.start),
                        12.,
                        false,
                        color,
                    );
                    if hit.clicked() {
                        play = Some((l.start, l.speaker == "我", l.end - l.start));
                    }
                }
            });
            let highlight = self
                .ui_state
                .chat
                .highlight
                .as_ref()
                .is_some_and(|(id, ts)| id == &l.id && ts.elapsed().as_secs() < 5);
            let row = ui.add(
                egui::Label::new(
                    label(&l.text, 15., false, INK)
                        .line_height(Some(23.))
                        .background_color(if highlight { PALE } else { CLEAR }),
                )
                .wrap()
                .selectable(true),
            );
            if self.ui_state.chat.jump.as_ref() == Some(&l.id) {
                row.scroll_to_me(Some(Align::Center));
                self.ui_state.chat.jump = None;
                self.ui_state.chat.highlight = Some((l.id.clone(), Instant::now()));
            }
            row.context_menu(|ui| {
                if ui
                    .add_enabled(
                        !n.active || self.clock.elapsed() > l.end + 2.,
                        Button::new("回听这句话"),
                    )
                    .clicked()
                {
                    play = Some((l.start, l.speaker == "我", l.end - l.start));
                    ui.close_menu();
                }
                if ui.button("引用并提问").clicked() {
                    self.ui_state.chat.attach(n, l);
                    self.ui_state.assistant = true;
                    ui.close_menu();
                }
                if ui.button("指定说话人").clicked() {
                    rename = Some((l.speaker.clone(), name.to_owned(), l.clone()));
                    ui.close_menu();
                }
                if ui.button("复制原话").clicked() {
                    ui.ctx().copy_text(l.text.clone());
                    ui.close_menu();
                }
            });
            ui.add_space(5.);
        }
        if let Some(value) = rename {
            self.rename = Some(value);
        }
        if let Some((k, v, line)) = &mut self.rename {
            let mut close = false;
            let modal = egui::Modal::new(Id::new("rename"))
                .frame(card())
                .show(ui.ctx(), |ui| {
                    ui.set_width(380.);
                    ui.label(label("指定说话人", 18., true, INK));
                    ui.add(egui::Label::new(&line.text).truncate());
                    ui.add(
                        TextEdit::singleline(v)
                            .desired_width(f32::INFINITY)
                            .margin(9.),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(!v.trim().is_empty(), primary("应用到本场会议"))
                            .clicked()
                        {
                            n.names.insert(k.clone(), v.trim().to_owned());
                            self.dirty = true;
                            close = true;
                        }
                        if !n.active
                            && can_register(n, line)
                            && ui
                                .add_enabled(!self.busy, Button::new("已获同意，登记声纹"))
                                .clicked()
                        {
                            let name = v.trim().to_owned();
                            let sample = line.clone();
                            let key = n.id.clone();
                            let send = self.tx.clone();
                            self.busy = true;
                            std::thread::spawn(move || {
                                let result = voice::enroll(&key, &sample, &name)
                                    .map(|_| (sample.speaker, name))
                                    .map_err(|e| e.to_string());
                                let _ = send.send(Event::Enrolled(key, result));
                            });
                            close = true;
                        }
                        if ui.button("取消").clicked() {
                            close = true;
                        }
                    });
                });
            if close || modal.should_close() {
                self.rename = None;
            }
        }
        if let Some((start, me, length)) = play {
            if let Err(e) = self.play(start, me, Some(length)) {
                self.status = e.to_string();
            }
        }
    }
}
