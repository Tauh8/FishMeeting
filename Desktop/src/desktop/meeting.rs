use super::*;

fn action(ui: &mut Ui, r: Rect, symbol: &str, title: &str, selected: bool) -> bool {
    let hit = target(ui, r, ("action", symbol));
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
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
    pub(super) fn end_session(&mut self) {
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Release);
            self.stopping = true;
            self.capture = None;
        }
    }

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
            let title = &self.notes[i].title;
            let limit = right - x - 508.;
            let text_size = ui
                .painter()
                .layout_no_wrap(title.clone(), font(16., true), INK)
                .size();
            let r = box_at(
                x,
                (TOP - text_size.y) * 0.5,
                text_size.x.min(limit),
                text_size.y,
            );
            clipped(ui, r, title, 16., true, INK);
            let drag = ui.interact(
                box_at(area.left(), 0., right - area.left() - 503., TOP),
                Id::new("drag-meeting"),
                egui::Sense::drag(),
            );
            let hit = ui
                .interact(r, Id::new("rename-live"), egui::Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("修改会议名称");
            hit.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "修改会议名称")
            });
            if drag.drag_started_by(egui::PointerButton::Primary)
                || hit.drag_started_by(egui::PointerButton::Primary)
            {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            } else if hit.clicked() {
                self.dialog(Dialog::Rename, title.clone());
            }
            let paused = self.clock.is_paused();
            if !self.stopping
                && action(
                    ui,
                    box_at(right - 190., 11., 80., 34.),
                    if paused { "play.fill" } else { "pause.fill" },
                    if paused { "继续" } else { "暂停" },
                    paused,
                )
            {
                self.clock.set(!paused);
                self.watches.barrier(self.clock.elapsed());
                self.minutes.invalidate();
                self.alert.clear();
                self.drafts = Default::default();
                self.level = -1.;
            }
            let end = box_at(right - 98., 11., 98., 34.);
            let finish = if self.stopping {
                let mut progress = child(ui, end, "saving-session");
                loading(&mut progress, "保存中");
                false
            } else {
                let finish = target(ui, end, "end-session");
                finish.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "结束会议")
                });
                tile(
                    ui,
                    end,
                    10,
                    if finish.hovered() {
                        ACCENT_HOVER
                    } else {
                        ACCENT
                    },
                    CLEAR,
                );
                center(ui, end.center(), "结束会议", 14., true, WHITE);
                finish.clicked()
            };
            if finish {
                self.end_session();
            }
        } else {
            let back = box_at(x - 12., 11., 94., 34.);
            let prev = self.ui_state.previous;
            if action(ui, back, "chevron.left", "返回", false) && !self.busy {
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
            hit.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    if project.is_empty() {
                        "加入项目"
                    } else {
                        "更换项目"
                    },
                )
            });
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
            box_at(right - if live { 291. } else { 203. }, 11., 96., 34.),
            "bubble.left.and.bubble.right",
            "问助手",
            self.ui_state.assistant,
        ) {
            self.ui_state.assistant = !self.ui_state.assistant;
        }
        if action(
            ui,
            box_at(right - if live { 390. } else { 304. }, 11., 94., 34.),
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
        let local = self.config.speech.trim().is_empty();
        let empty = self.notes[i].points.is_empty();
        let has_speech = !self.notes[i].lines.is_empty();
        let can_request = !self.stopping
            && !(live && (self.clock.is_paused() || local))
            && (self.tab == 0 || (!live && self.tab == 1 && empty && has_speech));
        let needs_setup = can_request
            && empty
            && (live || has_speech)
            && providers::endpoint(&self.config.for_lane(if live { "slow" } else { "minutes" }))
                .is_err();
        if self.busy {
            let mut busy = child(
                ui,
                box_at(right - if live { 501. } else { 415. }, 11., 105., 34.),
                "wait",
            );
            loading(
                &mut busy,
                if self.status.contains("转写") {
                    "转写中"
                } else {
                    "整理中"
                },
            );
        } else if !live && self.notes[i].lines.is_empty() && self.tab == 0 {
            if action(
                ui,
                box_at(right - 416., 11., 105., 34.),
                "waveform",
                "录音转写",
                false,
            ) {
                self.open_transcription(i);
            }
        } else if needs_setup {
            if action(
                ui,
                box_at(right - if live { 501. } else { 416. }, 11., 105., 34.),
                "gearshape",
                "配置纪要",
                false,
            ) {
                self.model_settings(settings::Pane::Providers);
                return;
            }
        } else if has_speech
            && can_request
            && action(
                ui,
                box_at(right - if live { 501. } else { 416. }, 11., 105., 34.),
                "doc.text",
                if live {
                    "更新纪要"
                } else if self.notes[i].points.is_empty() {
                    "生成纪要"
                } else {
                    "重新生成"
                },
                false,
            )
        {
            if !empty
                && providers::endpoint(&self.config.for_lane(if live { "slow" } else { "minutes" }))
                    .is_err()
            {
                self.model_settings(settings::Pane::Providers);
                return;
            }
            self.tab = 0;
            self.ai(String::new());
        }
        let y = TOP;
        // The outline lives inside the document. Switching tabs must not
        // recenter the title, tab targets, or trailing actions.
        let hero_height = if local { 52. } else { 137. };
        let top = y + if live { hero_height } else { 104. };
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
            let hero = box_at(area.left(), y, area.width(), hero_height);
            tile(ui, hero, 0, SUBTLE, CLEAR);
            icon(ui, pos2(x + 7., y + 25.), "waveform", 15., ACCENT);
            let dormant = self.stopping || self.clock.is_paused() || self.level < 0.;
            let heading = if local && self.stopping {
                "正在保存"
            } else if local && self.clock.is_paused() {
                "录音已暂停"
            } else if local && self.level < 0. {
                "正在连接音频设备"
            } else if dormant || local {
                if self.mic {
                    "电脑声音和麦克风"
                } else {
                    "电脑声音"
                }
            } else {
                "当前正在聊"
            };
            let heading_area = left(ui, pos2(x + 24., y + 25.), heading, 13., true, ACCENT);
            if !dormant {
                text(
                    ui,
                    pos2(right, y + 25.),
                    Align2::RIGHT_CENTER,
                    if self.level == 0. {
                        "暂无声音"
                    } else {
                        "录音中"
                    },
                    12.,
                    true,
                    MUTED,
                );
            }
            if let Some(c) = &self.capture {
                let state = if c.waiting {
                    "等待窗口恢复"
                } else if c.preview.is_none() {
                    "连接中"
                } else {
                    "采集中"
                };
                let start = heading_area.right() + 26.;
                let rect = box_at(start, y + 9., (right - start - 188.).min(380.), 32.);
                clipped(
                    ui,
                    rect,
                    &format!("{state}  ·  {}", c.window.title),
                    12.,
                    false,
                    MUTED,
                );
                ui.interact(rect, Id::new("capture-name"), egui::Sense::hover())
                    .on_hover_text(&c.window.title);
                if action(
                    ui,
                    box_at(right - 172., y + 8., 100., 34.),
                    "stop.fill",
                    "停止采集",
                    false,
                ) {
                    self.choose_window(None);
                }
            }
            if !local {
                let note = &self.notes[i];
                let last = if self.stopping {
                    "正在保存本场会议"
                } else if self.clock.is_paused() {
                    "录音已暂停"
                } else if self.level < 0. {
                    "正在连接音频设备"
                } else if !self.minutes.preview.is_empty() {
                    self.minutes.preview.as_str()
                } else {
                    note.points
                        .last()
                        .map(|p| p.text.as_str())
                        .or_else(|| note.lines.last().map(|l| l.text.as_str()))
                        .unwrap_or("等待第一段发言…")
                };
                let mut preview = child(ui, box_at(x, y + 44., right - x, 78.), "latest");
                preview.add(
                    egui::Label::new(label(last, 18., true, INK).line_height(Some(25.))).wrap(),
                );
                if let Some(l) = note
                    .lines
                    .last()
                    .filter(|_| !dormant && !note.points.is_empty())
                {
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
            }
        } else {
            if action(
                ui,
                box_at(area.right() - inset - 106., y + 18., 106., 34.),
                "doc.badge.arrow.up",
                "会议材料",
                !self.notes[i].materials.is_empty(),
            ) {
                self.dialog(Dialog::Materials, String::new());
            }
            let mut title = child(
                ui,
                box_at(body_x, y + 19., area.width() - inset * 2. - 112., 55.),
                "meeting-title",
            );
            let text = &self.notes[i].title;
            let size = title
                .painter()
                .layout_no_wrap(text.clone(), font(24., true), INK)
                .size();
            title.set_width(size.x.min(title.available_width()));
            let response = title.add(egui::Label::new(label(text, 24., true, INK)).truncate());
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
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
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
        let copy_text = if self.tab == 0 {
            "复制纪要"
        } else {
            "复制原文"
        };
        let small_copy = width < 560.;
        let copy_width = if content.is_none() {
            0.
        } else if small_copy {
            38.
        } else {
            96.
        };
        let has_tool = !live && ((self.tab == 1 && !self.busy) || (self.tab == 0 && !empty));
        let playback_row = self.tab == 0 && self.reader.is_reading() && width < 625.;
        let overflow = has_tool && !playback_row && show_export && width < 410.;
        let mut copy = false;
        if overflow {
            // Only the smallest split views need a menu. Keep export visible.
            let r = box_at(copy_right - 36., top + 4., 36., 34.);
            let mut menu = child(ui, r, "more-document-actions");
            menu.visuals_mut().button_frame = false;
            menu.spacing_mut().button_padding = vec2(7., 6.);
            let more = menu
                .menu_button(label("•••", 13., true, INK), |ui| {
                    ui.set_min_width(122.);
                    if ui.button(copy_text).clicked() {
                        copy = true;
                        ui.close_menu();
                    }
                    self.document_tool(ui, i);
                })
                .response
                .on_hover_text("更多操作");
            more.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "更多操作")
            });
        } else if has_tool && !playback_row {
            let tool_right = copy_right - copy_width;
            let tools = box_at(tx, top + 4., (tool_right - tx).max(1.), 34.);
            let mut controls = child(ui, tools, "document-actions");
            controls.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().button_padding = vec2(7., 6.);
                ui.visuals_mut().button_frame = false;
                self.document_tool(ui, i);
            });
        }
        if let Some(content) = content {
            if show_export {
                self.export_menu(ui, box_at(end - 76., top + 4., 76., 34.), i, content);
            }
            if !overflow {
                copy = if small_copy {
                    glyph(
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
            }
            if copy {
                let n = &self.notes[i];
                let text = if self.tab == 1 {
                    n.transcript()
                } else {
                    format!("# {}\n{}", n.title, minutes::document::markdown(n))
                };
                ui.ctx().copy_text(text);
                self.feedback(if self.tab == 1 {
                    "已复制原文"
                } else {
                    "已复制纪要"
                });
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
                    1 => self.transcription(ui, i),
                    4 => {
                        if self.notes[i].photos.is_empty() {
                            placeholder(
                                ui,
                                Art::Slides,
                                "暂无会议画面",
                                if live && self.capture.is_some() {
                                    "检测到翻页后，截图会显示在这里"
                                } else {
                                    if live {
                                        "从左侧选择窗口，自动捕捉翻页"
                                    } else {
                                        "本场未保存截图"
                                    }
                                },
                            );
                        }
                        let n = &self.notes[i];
                        let mut current = None;
                        if let Some(c) = self.capture.as_ref().filter(|_| live) {
                            if let Some(p) = &c.preview {
                                ui.label(label(
                                    if c.waiting {
                                        "上次画面"
                                    } else {
                                        "当前画面"
                                    },
                                    14.,
                                    true,
                                    INK,
                                ));
                                if let Some(idx) = n.photos.iter().position(|x| x.id == p.id) {
                                    self.images.thumbnail(
                                        ui,
                                        &n.photos,
                                        idx,
                                        ui.available_width().min(412.),
                                    );
                                    Gallery::photo_times(ui, n, idx);
                                    current = Some(idx);
                                }
                                if n.photos.len() > 1 {
                                    ui.separator();
                                }
                            }
                        }
                        let photos = &n.photos;
                        let indices = if live {
                            (0..photos.len())
                                .rev()
                                .filter(|&i| Some(i) != current)
                                .collect::<Vec<_>>()
                        } else {
                            (0..photos.len()).collect()
                        };
                        self.images.grid(ui, n, &indices, false);
                    }
                    _ => {
                        let n = &mut self.notes[i];
                        if has_tool && playback_row {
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
                            } else if live && self.stopping {
                                ("保存中", "正在整理本场录音")
                            } else if live && self.clock.is_paused() {
                                ("纪要已暂停更新", "点击「继续」恢复录音")
                            } else if live && self.config.speech.trim().is_empty() {
                                ("会后整理纪要", "结束录音后，可用录音转写生成纪要")
                            } else if !live && n.lines.is_empty() {
                                ("还没有纪要", "点击「录音转写」识别本场发言")
                            } else if needs_setup {
                                ("整理讨论要点", "选择纪要模型后，即可整理这场讨论")
                            } else if live {
                                ("等待第一段纪要", "讨论开始后，关键内容会在这里更新")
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

    fn open_transcription(&mut self, i: usize) {
        self.ui_state.tracks = recording::tracks(&self.notes[i].id);
        self.dialog(Dialog::Transcribe, String::new());
    }
    fn document_tool(&mut self, ui: &mut Ui, i: usize) {
        if self.tab == 0 {
            self.reader
                .controls(ui, &self.notes[i], &self.config, &self.tx, &mut self.player);
        } else {
            let caption = if self.notes[i].lines.is_empty() {
                "用录音转写"
            } else {
                "重新转写"
            };
            if ui.button(label(caption, 13., false, ACCENT)).clicked() {
                ui.close_menu();
                self.open_transcription(i);
            }
        }
    }
    fn transcription(&mut self, ui: &mut Ui, i: usize) {
        let n = &mut self.notes[i];
        if n.lines.is_empty() && self.drafts.iter().all(String::is_empty) && !self.busy {
            let (title, hint) = if !n.active {
                ("暂无转写内容", "点击「用录音转写」识别本场发言")
            } else if self.stopping {
                ("保存中", "正在整理本场录音")
            } else if self.clock.is_paused() {
                ("已暂停记录", "点击「继续」恢复录音")
            } else if self.config.speech.trim().is_empty() {
                ("本机录音", "会议结束后，可以把录音转成文字")
            } else {
                ("发言记录", "这里会按时间列出每位发言人的原话")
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
                    hit.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            format!("回听 {}", stamp(l.start)),
                        )
                    });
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
                .is_some_and(|(id, ts)| id == &l.id && ts.elapsed().as_secs() < 5)
                || self.ui_state.search_result.as_ref() == Some(&l.id);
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
                    let register = !n.active && can_register(n, line);
                    if register {
                        ui.label(label(
                            "登记会将姓名和这段发言（最多 30 秒）上传到火山引擎。",
                            12.,
                            false,
                            MUTED,
                        ));
                        if self.invitation.active() {
                            ui.label("当前使用共享语音账户");
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(!v.trim().is_empty(), primary("应用到本场会议"))
                            .clicked()
                        {
                            n.names.insert(k.clone(), v.trim().to_owned());
                            self.dirty = true;
                            close = true;
                        }
                        if register
                            && ui
                                .add_enabled(
                                    !self.busy && !v.trim().is_empty(),
                                    Button::new("已获同意，登记声纹"),
                                )
                                .clicked()
                        {
                            let name = v.trim().to_owned();
                            let sample = line.clone();
                            let speech = if self.config.speech.trim().is_empty() {
                                self.config.file_key.clone()
                            } else {
                                self.config.speech.clone()
                            };
                            let key = n.id.clone();
                            let send = self.tx.clone();
                            self.busy = true;
                            std::thread::spawn(move || {
                                let result = voice::change(
                                    &speech,
                                    voice::Change::Register {
                                        name: name.clone(),
                                        sample: voice::Sample::Meeting(key.clone(), sample.clone()),
                                        replace: false,
                                    },
                                )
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
