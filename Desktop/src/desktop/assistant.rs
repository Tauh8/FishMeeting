use super::*;

#[derive(Default)]
pub(crate) struct Chat {
    pub(super) expanded: bool,
    pub(super) from: Option<usize>,
    pub(super) history: bool,
    pub(super) picker: bool,
    pub(super) focus: bool,
    pub(super) bottom: bool,
    pub(super) quote: Option<String>,
    pub(super) error: Option<(String, String)>,
    pub(super) jump: Option<String>,
    pub(super) highlight: Option<(String, Instant)>,
    composing: bool,
    search: String,
    model_filter: String,
    hidden_material_warning: Option<(String, Vec<String>)>,
    pub(super) open_models: bool,
    copied: Option<(usize, Instant)>,
}
impl Chat {
    pub(crate) fn attach(&mut self, n: &Note, l: &Line) {
        self.quote = Some(format!(
            "{} [{}]  {}",
            n.speaker(&l.speaker),
            stamp(l.start),
            l.text
        ));
        self.focus = true;
        self.history = false;
        self.picker = false;
    }
    fn select(&mut self, start: usize) {
        *self = Self {
            expanded: self.expanded,
            from: Some(start),
            focus: true,
            bottom: true,
            ..Default::default()
        };
    }
}

enum Action {
    Send(String),
    Quote(String),
    Locate(String),
    Attach(usize),
    Conversation(usize),
    Settings,
    Materials,
    Model(providers::Route),
    Error(String),
}
impl App {
    pub(super) fn assistant_panel(&mut self, ui: &mut Ui, r: Rect) {
        let n = &self.notes[self.selected];
        let chat = &mut self.ui_state.chat;
        let pending = self.ui_state.replies.get(&n.id);
        let from = pending
            .map(|v| v.from)
            .unwrap_or_else(|| completion::start(n, chat.from));
        let busy = pending.is_some();
        if let Some(reply) = pending {
            chat.from = Some(reply.from);
        }
        let pad = if r.width() < 350. { 14. } else { 19. };
        let x = r.left() + pad;
        let w = r.width() - 2. * pad;
        tile(ui, r, 0, SUBTLE, CLEAR);
        line(ui, r.left_top(), r.left_bottom());
        line(ui, r.left_top(), r.right_top());
        let y = r.top() + 26.;
        icon(
            ui,
            pos2(x + 9., y),
            "bubble.left.and.bubble.right",
            18.,
            ACCENT,
        );
        left(ui, pos2(x + 27., y), "会议助手", 15., true, INK);
        let right = r.right() - pad - 8.;
        if glyph(ui, pos2(right, y), "xmark", "关闭助手", false) {
            self.ui_state.assistant = false;
        }
        if glyph(
            ui,
            pos2(right - 34., y),
            if chat.expanded {
                "arrow.down.right.and.arrow.up.left"
            } else {
                "arrow.up.left.and.arrow.down.right"
            },
            if chat.expanded {
                "还原宽度"
            } else {
                "展开助手"
            },
            false,
        ) {
            chat.expanded = !chat.expanded;
        }
        if !busy
            && !n.chat.is_empty()
            && glyph(
                ui,
                pos2(right - 68., y),
                "clock.arrow.circlepath",
                "对话记录",
                chat.history,
            )
        {
            chat.history = !chat.history;
            chat.picker = false;
        }
        if !busy
            && (from < n.chat.len() || chat.history)
            && glyph(
                ui,
                pos2(right - 102., y),
                "square.and.pencil",
                "新对话",
                false,
            )
        {
            chat.select(n.chat.len());
        }
        let mut do_next = None;
        let mut stop = false;
        let mut send = false;
        let mut submitted = None;
        let mut top = r.top() + 54.;
        let mut bottom = r.bottom() - pad;
        if !chat.history {
            let key = Id::new("ask");
            let active = ui.memory(|m| m.has_focus(key));
            let height = ui
                .painter()
                .layout(self.question.clone(), font(14.5, false), INK, w - 30.)
                .size()
                .y;
            let h = height.clamp(37., (r.height() * 0.21).clamp(44., 130.));
            let quote_h = if chat.quote.is_some() { 38. } else { 0. };
            let input = box_at(x, bottom - h - 59. - quote_h, w, h + 59. + quote_h);
            shadow(ui, input, 17, 16, 13);
            tile(ui, input, 17, WHITE, if active { ACCENT } else { EDGE });
            if let Some(q) = &chat.quote {
                let reference = box_at(x + 10., input.top() + 10., w - 20., 32.);
                tile(ui, reference, 6, PALE, CLEAR);
                icon(
                    ui,
                    reference.left_center() + vec2(15., 0.),
                    "quote.opening",
                    13.,
                    ACCENT,
                );
                let title = box_at(
                    reference.left() + 29.,
                    reference.top(),
                    reference.width() - 60.,
                    32.,
                );
                clipped(ui, title, q, 12., false, INK);
                ui.interact(title, Id::new("quote-preview"), egui::Sense::hover())
                    .on_hover_text(q);
                if glyph(
                    ui,
                    reference.right_center() - vec2(16., 0.),
                    "xmark.circle.fill",
                    "移除引用",
                    false,
                ) {
                    chat.quote = None;
                }
            }
            let hint = if chat.quote.is_some() {
                "针对这段内容提问…"
            } else if n.chat.len() > from {
                "继续追问…"
            } else {
                "问会议助手…"
            };
            let editor = box_at(x + 14., input.top() + 12. + quote_h, w - 28., h + 1.);
            let mut edit = child(ui, editor, "composer");
            let mut ime_frame = false;
            if active {
                ui.input(|i| {
                    for e in &i.events {
                        if let egui::Event::Ime(v) = e {
                            ime_frame = true;
                            chat.composing =
                                matches!(v,egui::ImeEvent::Preedit(t) if !t.is_empty());
                        }
                    }
                });
            } else {
                chat.composing = false;
            }
            if active && !ime_frame && !chat.composing {
                // Egui's consume_key also accepts Shift, which belongs to the multiline editor.
                send=ui.input_mut(|i|{
                    let mut hit=false;
                    i.events.retain(|event|{
                        let plain=matches!(event,egui::Event::Key{key:egui::Key::Enter,pressed:true,repeat:false,modifiers,..} if modifiers.is_none());
                        hit|=plain;
                        !plain
                    });
                    hit
                });
            }
            // egui represents the IME marked range with its text selection.
            // Only hide the highlight while composing, preserving replacement
            // and actual mouse/keyboard selections after commit.
            if chat.composing {
                edit.visuals_mut().selection.bg_fill = Color32::TRANSPARENT;
            }
            egui::ScrollArea::vertical()
                .id_salt("compose-scroll")
                .auto_shrink([false, false])
                .show(&mut edit, |ui| {
                    let response = ui.add(
                        TextEdit::multiline(&mut self.question)
                            .id(key)
                            .desired_width(f32::INFINITY)
                            .font(font(14.5, false))
                            .desired_rows(2)
                            .margin(0.)
                            .frame(false)
                            .return_key(egui::KeyboardShortcut::new(
                                egui::Modifiers::SHIFT,
                                egui::Key::Enter,
                            ))
                            .hint_text(label(hint, 14.5, false, MUTED)),
                    );
                    if chat.focus {
                        response.request_focus();
                        chat.focus = false;
                    }
                });
            let foot = input.bottom() - 26.;
            if glyph(
                ui,
                pos2(x + 25., foot),
                "text.quote",
                "引用会议原话",
                chat.picker,
            ) {
                chat.picker = !chat.picker;
                chat.search.clear();
            }
            if glyph(ui, pos2(x + 59., foot), "bolt", "快捷提问", false) {
                chat.picker = false;
                let popup = Id::new("quick-ask");
                ui.memory_mut(|m| m.toggle_popup(popup));
            }
            let quick = Id::new("quick-ask");
            let anchor = ui.interact(
                box_at(x + 44., foot - 15., 30., 30.),
                Id::new("prompts-anchor"),
                egui::Sense::hover(),
            );
            egui::popup_above_or_below_widget(
                ui,
                quick,
                &anchor,
                egui::AboveOrBelow::Above,
                egui::PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    ui.set_min_width(195.);
                    for (title, template) in prompts(n.active) {
                        if ui.button(title).clicked() {
                            if !self.question.trim().is_empty() {
                                self.question.push('\n');
                            }
                            self.question.push_str(template);
                            chat.focus = true;
                            ui.close_menu();
                        }
                    }
                },
            );
            let send_at = pos2(input.right() - 27., foot);
            let mut margin = 82.;
            if n.active {
                let bell = pos2(x + 93., foot);
                if glyph(
                    ui,
                    bell,
                    "bell",
                    "事件提醒",
                    !self.watches.pending.is_empty(),
                ) {
                    ui.memory_mut(|m| m.toggle_popup(Id::new("event-watches")));
                }
                if !self.watches.pending.is_empty() {
                    ui.painter().circle_filled(bell + vec2(7., -7.), 3., ACCENT);
                }
                let anchor = ui.interact(
                    Rect::from_center_size(bell, Vec2::splat(26.)),
                    Id::new("event-anchor"),
                    egui::Sense::hover(),
                );
                egui::popup_above_or_below_widget(
                    ui,
                    Id::new("event-watches"),
                    &anchor,
                    egui::AboveOrBelow::Above,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        ui.set_width(246.);
                        if self.watches.pending.is_empty() {
                            ui.label("暂无事件提醒");
                        } else if let Some(note) = self.watches.model_notice {
                            ui.label(label(note, 12.5, false, MUTED));
                        }
                        self.watches.pending.retain(|w| {
                            !ui.horizontal(|ui| {
                                ui.add_sized([175., 28.], egui::Label::new(&w.title).truncate())
                                    .on_hover_text(&w.title);
                                ui.link("取消").clicked()
                            })
                            .inner
                        });
                        if ui.button("设置事件提醒").clicked() {
                            self.question = "请在…时提醒我".into();
                            chat.focus = true;
                            ui.close_menu();
                        }
                    },
                );
                margin += 34.;
            }
            let model_limit = (w - margin - 52.).max(40.);
            let ready = !chat.composing && !self.question.trim().is_empty();
            // With no choices, the empty state already leads to setup.
            let has_choices = (!self.config.key.trim().is_empty()
                && !self.config.model.trim().is_empty())
                || self
                    .config
                    .routes
                    .values()
                    .any(|r| !r.key.trim().is_empty() && !r.model.is_empty())
                || (!self.invitation.active()
                    && self
                        .preferences
                        .connections()
                        .iter()
                        .any(|c| !c.key.trim().is_empty() && !c.models.is_empty()));
            if !has_choices && std::mem::take(&mut chat.open_models) {
                do_next = Some(Action::Settings);
            }
            if has_choices || !n.chat.is_empty() {
                let model_name = if let Some(route) = self.config.route("chat") {
                    route.model.as_str()
                } else if self.config.key.trim().is_empty() {
                    "选择模型"
                } else {
                    &self.config.model
                };

                let name_w = ui
                    .painter()
                    .layout_no_wrap(model_name.into(), font(12., false), MUTED)
                    .size()
                    .x
                    .min(model_limit - 31.);
                let model = box_at(
                    send_at.x - 24. - name_w - 31.,
                    foot - 15.,
                    name_w + 31.,
                    30.,
                );
                let model_hit = target(ui, model, "chat-model")
                    .on_hover_text(format!("{} · 切换模型", model_name));
                tile(
                    ui,
                    model,
                    14,
                    if model_hit.hovered() { PALE } else { SUBTLE },
                    CLEAR,
                );
                clipped(
                    ui,
                    box_at(model.left() + 9., model.top(), name_w + 2., 30.),
                    model_name,
                    12.,
                    false,
                    if model_hit.hovered() { ACCENT } else { MUTED },
                );
                icon(
                    ui,
                    model.right_center() - vec2(11., 0.),
                    "chevron.down",
                    12.,
                    MUTED,
                );
                let menu = Id::new("assistant-models");
                model_hit.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        format!("切换模型 {model_name}"),
                    )
                });
                if std::mem::take(&mut chat.open_models) {
                    chat.model_filter.clear();
                    ui.memory_mut(|m| m.open_popup(menu));
                } else if model_hit.clicked() {
                    chat.model_filter.clear();
                    ui.memory_mut(|m| m.toggle_popup(menu));
                }
                egui::popup_above_or_below_widget(
                    ui,
                    menu,
                    &model_hit,
                    egui::AboveOrBelow::Above,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        ui.set_width(278.);
                        ui.spacing_mut().item_spacing = vec2(5., 5.);
                        let mut choices = Vec::new();
                        let current = self.config.for_lane("chat");
                        if !self.invitation.active() {
                            for source in self
                                .preferences
                                .connections()
                                .iter()
                                .filter(|s| !s.key.trim().is_empty())
                            {
                                for name in &source.models {
                                    let r = source.route(name);
                                    if !choices.iter().any(|(_, v)| v == &r) {
                                        choices.push((source.name.clone(), r));
                                    }
                                }
                            }
                        }
                        for lane in ["chat", "minutes", "fast", "slow"] {
                            let c = self.config.for_lane(lane);
                            let r = providers::Route {
                                base: c.base,
                                key: c.key,
                                model: c.model,
                            };
                            if !r.key.is_empty()
                                && !r.model.is_empty()
                                && !choices.iter().any(|(_, v)| v == &r)
                            {
                                choices.push((String::new(), r));
                            }
                        }
                        choices.sort_by_key(|(_, r)| {
                            !(r.base == current.base
                                && r.key == current.key
                                && r.model == current.model)
                        });
                        if choices.len() > 6 {
                            ui.add(
                                TextEdit::singleline(&mut chat.model_filter)
                                    .hint_text("搜索模型")
                                    .margin(6.)
                                    .desired_width(f32::INFINITY),
                            );
                        }
                        let q = chat.model_filter.trim().to_lowercase();
                        egui::ScrollArea::vertical()
                            .max_height(208.)
                            .show(ui, |ui| {
                                let mut shown = 0;
                                for (name, route) in choices {
                                    let mut text = route.model.clone();
                                    if !name.is_empty()
                                        && !text.to_lowercase().starts_with(&name.to_lowercase())
                                    {
                                        text.push_str(&format!("   ·   {name}"));
                                    }
                                    if !text.to_lowercase().contains(&q) {
                                        continue;
                                    }
                                    shown += 1;
                                    let on = route.model == current.model
                                        && route.key == current.key
                                        && route.base == current.base;
                                    let (r, hit) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 34.),
                                        egui::Sense::click(),
                                    );
                                    hit.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::WidgetType::Button,
                                            true,
                                            &text,
                                        )
                                    });
                                    if on || hit.hovered() {
                                        tile(ui, r, 7, if on { PALE } else { HOVER }, CLEAR);
                                    }
                                    clipped(
                                        ui,
                                        box_at(r.left() + 9., r.top(), r.width() - 40., 34.),
                                        &text,
                                        13.,
                                        on,
                                        if on { ACCENT } else { INK },
                                    );
                                    if on {
                                        icon(
                                            ui,
                                            r.right_center() - vec2(16., 0.),
                                            "checkmark",
                                            14.,
                                            ACCENT,
                                        );
                                    }
                                    if hit
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(text)
                                        .clicked()
                                    {
                                        if !on {
                                            do_next = Some(Action::Model(route));
                                        }
                                        ui.close_menu();
                                    }
                                }
                                if shown == 0 && !q.is_empty() {
                                    ui.label(label("没有匹配的模型", 13., false, MUTED));
                                }
                            });
                        ui.separator();
                        if ui
                            .link(if self.invitation.active() {
                                "管理邀请配置"
                            } else {
                                "＋ 配置新模型"
                            })
                            .clicked()
                        {
                            do_next = Some(Action::Settings);
                            ui.close_menu();
                        }
                    },
                );
            }
            let send_rect = Rect::from_center_size(send_at, Vec2::splat(34.));
            let control = if busy || ready {
                target(ui, send_rect, "send")
            } else {
                ui.interact(send_rect, ui.id().with("send"), egui::Sense::hover())
            };
            control.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    busy || ready,
                    if busy { "停止回答" } else { "发送" },
                )
            });
            let control = control.on_hover_text(if busy {
                "停止回答"
            } else if ready {
                "发送 ↵   换行 ⇧↵"
            } else {
                "输入问题后发送"
            });
            ui.painter().circle_filled(
                send_at,
                16.5,
                if busy {
                    INK
                } else if ready {
                    ACCENT
                } else {
                    PALE
                },
            );
            icon(
                ui,
                send_at,
                if busy { "stop.fill" } else { "arrow.up" },
                if busy { 12. } else { 15. },
                if busy || ready { WHITE } else { MUTED },
            );
            if busy {
                stop = control.clicked();
            } else if (control.clicked() || send) && ready {
                let q = self.question.trim();
                submitted = Some(q.to_owned());
                do_next = Some(Action::Send(if let Some(quote) = &chat.quote {
                    format!("> {}\n\n{q}", quote.replace('\n', " "))
                } else {
                    q.into()
                }));
            }
            bottom = input.top() - 13.;
            if !n.materials.is_empty() {
                let config = self.config.for_lane("chat");
                if let Some(warning) = materials::warning(&config, &n.materials) {
                    let key = (
                        config.model.clone(),
                        n.materials.iter().map(|f| f.digest.clone()).collect(),
                    );
                    if chat.hidden_material_warning.as_ref() != Some(&key) {
                        let bar = box_at(x + 4., bottom - 30., w - 38., 28.);
                        clipped(ui, bar, "部分材料无法读取，切换模型", 12.5, true, ACCENT);
                        let select = target(ui, bar, "attached");
                        select.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "切换模型")
                        });
                        if select.on_hover_text(warning).clicked() {
                            chat.open_models = true;
                        }
                        if glyph(
                            ui,
                            pos2(x + w - 15., bar.center().y),
                            "xmark",
                            "关闭材料提示",
                            false,
                        ) {
                            chat.hidden_material_warning = Some(key);
                        }
                        bottom -= 34.;
                    }
                } else {
                    chat.hidden_material_warning = None;
                }
            }
        }
        if chat.picker {
            let search = box_at(x, top, w, 34.);
            tile(ui, search, 10, WHITE, EDGE);
            icon(
                ui,
                search.left_center() + vec2(17., 0.),
                "magnifyingglass",
                14.,
                MUTED,
            );
            field(
                ui,
                box_at(x + 32., top, w - 45., 34.),
                "find-quote",
                &mut chat.search,
                "搜索原话或说话人",
            );
            top += 44.;
        }
        let conversation = box_at(x, top, w, (bottom - top).max(1.));
        let mut body = child(ui, conversation, "conversation");
        body.spacing_mut().item_spacing = vec2(6., 8.);
        let list = chat.picker || chat.history;
        let output = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(!list)
            .id_salt(("turns", &n.id, from, chat.history, chat.picker))
            .show(&mut body, |ui| {
                if chat.history {
                    ui.label(label("对话记录", 13., true, MUTED));
                    if n.chat.is_empty() {
                        placeholder(ui, Art::Chat, "还没有对话", "提问后可在这里回顾");
                    }
                    for offset in n.thread_starts.iter().copied().rev().chain([0]) {
                        let Some(q) = n.chat.get(offset) else {
                            continue;
                        };
                        let (quote, title) = question_parts(q);
                        let title = if title == "帮我回答" {
                            quote.unwrap_or(title)
                        } else {
                            title
                        };
                        if picker_row(
                            ui,
                            offset,
                            title,
                            &format!("{} 轮对话", (completion::end(n, offset) - offset) / 2),
                            offset == from,
                        ) {
                            do_next = Some(Action::Conversation(offset));
                        }
                    }
                    return;
                }
                if chat.picker {
                    let query = chat.search.trim().to_lowercase();
                    let filtered = n
                        .lines
                        .iter()
                        .enumerate()
                        .rev()
                        .filter(|(_, l)| {
                            query.is_empty()
                                || l.text.to_lowercase().contains(&query)
                                || n.speaker(&l.speaker).to_lowercase().contains(&query)
                        })
                        .collect::<Vec<_>>();
                    if filtered.is_empty() {
                        if n.lines.is_empty() {
                            placeholder(ui, Art::Notes, "还没有转写内容", "转写后可选择发言提问");
                        } else {
                            placeholder(ui, Art::Lookup, "没有匹配的发言", "试试其他关键词");
                        }
                    }
                    for (idx, l) in filtered {
                        if picker_row(
                            ui,
                            idx,
                            &l.text,
                            &format!("{}    {}", n.speaker(&l.speaker), stamp(l.start)),
                            false,
                        ) {
                            do_next = Some(Action::Attach(idx));
                        }
                    }
                    return;
                }
                let history = &n.chat[from..completion::end(n, from)];
                if history.is_empty() && !busy && chat.error.is_none() {
                    let h = conversation.height();
                    if providers::endpoint(&self.config.for_lane("chat")).is_err() {
                        let caption = if self.invitation.active() {
                            "查看邀请码"
                        } else {
                            "配置模型"
                        };
                        if assistant_start(ui, h, "让助手帮你梳理会议", caption) {
                            do_next = Some(Action::Settings);
                        }
                    } else if !n.active
                        && n.lines.is_empty()
                        && n.points.is_empty()
                        && n.materials.is_empty()
                    {
                        if assistant_start(ui, h, "这场会议还没有转写", "添加会议材料")
                        {
                            do_next = Some(Action::Materials);
                        }
                    } else if self.question.trim().is_empty() {
                        if let Some(q) = welcome(ui, h, n.active, chat.quote.is_some()) {
                            self.question = q.into();
                            chat.focus = true;
                        }
                    } else if h > 160. {
                        let (area, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), h - 12.),
                            egui::Sense::hover(),
                        );
                        Art::Chat.draw(ui, area.center(), 67.);
                    }
                }
                for (i, pair) in history.chunks(2).enumerate() {
                    ui.push_id(("pair", i), |ui| {
                        bubble(ui, &pair[0]);
                        if let Some(v) = pair.get(1) {
                            answer(ui, v, n, &mut do_next, &mut self.ui_state.excerpt);
                            let (row, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 29.),
                                egui::Sense::hover(),
                            );
                            let a = row.left_center() + vec2(12., 0.);
                            let copied = chat
                                .copied
                                .is_some_and(|(idx, at)| idx == i && at.elapsed().as_secs() < 2);
                            if glyph(
                                ui,
                                a,
                                if copied { "checkmark" } else { "doc.on.doc" },
                                "复制回答",
                                copied,
                            ) {
                                ui.ctx().copy_text(v.clone());
                                chat.copied = Some((i, Instant::now()));
                            }
                            if glyph(
                                ui,
                                a + vec2(34., 0.),
                                "arrow.uturn.left",
                                "引用回答继续问",
                                false,
                            ) {
                                do_next = Some(Action::Quote(v.clone()));
                            }
                            if !busy
                                && glyph(
                                    ui,
                                    a + vec2(68., 0.),
                                    "arrow.clockwise",
                                    "重新回答",
                                    false,
                                )
                            {
                                do_next = Some(Action::Send(pair[0].clone()));
                            }
                            ui.add_space(9.);
                        }
                    });
                }
                if let Some(v) = pending {
                    bubble(ui, &v.question);
                    if v.answer.is_empty() || v.hide_json && v.answer.trim_start().starts_with('{')
                    {
                        loading(ui, "正在查阅本场发言");
                    } else {
                        ui.push_id("streaming-reply", |ui| {
                            answer(ui, &v.answer, n, &mut do_next, &mut self.ui_state.excerpt)
                        });
                    }
                }
                if let Some((q, error)) = &chat.error {
                    let missing = providers::endpoint(&self.config.for_lane("chat")).is_err();
                    let stopped = error == "已停止回答";
                    let unsent = q == self.question.trim()
                        || (!self.question.trim().is_empty()
                            && q.ends_with(&format!("\n\n{}", self.question.trim())));
                    if !unsent {
                        bubble(ui, q);
                    }
                    let short = if missing {
                        "选好模型就可以发出这条问题"
                    } else if error == "请在「模型与服务」中配置会议助手。" {
                        "模型已就绪"
                    } else if error.chars().count() > 52 {
                        "回答未完成"
                    } else {
                        error
                    };
                    let close = inline_message(ui, short, MUTED);
                    ui.horizontal_wrapped(|ui| {
                        if missing {
                            if ui.link("配置模型").clicked() {
                                do_next = Some(Action::Settings);
                            }
                        } else if ui
                            .link(if stopped {
                                "再问一次"
                            } else {
                                "重新发送"
                            })
                            .clicked()
                        {
                            do_next = Some(Action::Send(q.clone()));
                        }
                        if !missing
                            && !stopped
                            && short != error
                            && short != "模型已就绪"
                            && ui.link("查看详情").clicked()
                        {
                            do_next = Some(Action::Error(error.clone()));
                        }
                        if !unsent && self.question.is_empty() && ui.link("编辑问题").clicked()
                        {
                            self.question = q.clone();
                            chat.focus = true;
                            chat.quote = None;
                        }
                    });
                    if close {
                        chat.error = None;
                    }
                }
                if chat.bottom {
                    ui.scroll_to_cursor(Some(Align::BOTTOM));
                    chat.bottom = false;
                }
            });
        if !list && output.content_size.y - output.state.offset.y > conversation.height() + 24. {
            let at = conversation.center_bottom() - vec2(0., 19.);
            let b = Rect::from_center_size(at, Vec2::splat(31.));
            shadow(ui, b, 16, 9, 35);
            tile(ui, b, 16, WHITE, LINE);
            if glyph(ui, at, "arrow.down", "回到最新消息", false) {
                chat.bottom = true;
            }
        }
        if stop {
            if let Some(reply) = self.ui_state.replies.remove(&n.id) {
                chat.error = Some((reply.question, "已停止回答".into()));
            }
        }
        if let Some(action) = do_next {
            match action {
                Action::Conversation(offset) => {
                    chat.select(offset);
                    self.question.clear();
                }
                Action::Attach(index) => chat.attach(n, &n.lines[index]),
                Action::Quote(v) => {
                    chat.quote = Some(format!(
                        "助手回答 · {}",
                        v.chars().take(1600).collect::<String>()
                    ));
                    chat.focus = true;
                }
                Action::Locate(id) => {
                    self.tab = 1;
                    chat.jump = Some(id);
                }
                Action::Error(e) => self.dialog(Dialog::Notice, format!("会议助手 · {e}")),
                Action::Materials => self.dialog(Dialog::Materials, String::new()),
                Action::Settings => {
                    self.model_settings(settings::Pane::Providers);
                }
                Action::Model(route) => {
                    self.config.routes.insert("chat".into(), route);
                    self.save_config(false);
                    self.ui_state.chat.focus = true;
                }
                Action::Send(q) => {
                    let typed = self.question.trim();
                    let is_draft = q == typed || q.ends_with(&format!("\n\n{typed}"));
                    if self.ask_meeting(q, submitted) && is_draft {
                        self.question.clear();
                        self.ui_state.chat.quote = None;
                        self.ui_state.chat.focus = true;
                    }
                }
            }
        }
    }
}

fn prompts(live: bool) -> [(&'static str, &'static str); 3] {
    if live {
        [
            ("刚才 5 分钟说了什么？", "刚才 5 分钟说了什么？"),
            (
                "帮我接上这段讨论",
                "概括当前的分歧，给我一句适合接下来发言的建议。",
            ),
            ("还有哪些事没定？", "还有哪些事没定？请列出双方的观点。"),
        ]
    } else {
        [
            ("这场会敲定了什么？", "这场会敲定了什么？"),
            (
                "谁要在什么时候跟进？",
                "谁要在什么时候跟进？请按负责人列出任务和时间。",
            ),
            (
                "整理成一条群消息",
                "把本场会议的决定和下一步整理成一条可以发到工作群的简短消息。",
            ),
        ]
    }
}

fn assistant_start(ui: &mut Ui, h: f32, title: &str, action: &str) -> bool {
    let art = h > 184.;
    ui.add_space(((h - if art { 156. } else { 76. }) * 0.42).max(0.));
    ui.vertical_centered(|ui| {
        if art {
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 64.), egui::Sense::hover());
            Art::Chat.draw(ui, r.center(), 76.);
        }
        ui.label(label(title, 15., true, INK));
        ui.add(
            Button::new(label(action, 14., true, ACCENT))
                .fill(PALE)
                .min_size(vec2(126., 35.))
                .corner_radius(10),
        )
        .clicked()
    })
    .inner
}

fn welcome(ui: &mut Ui, h: f32, live: bool, quoted: bool) -> Option<&'static str> {
    let mut selected = None;
    let row_h = if h < 225. { 32. } else { 40. };
    let art_h = if h > 290. {
        56.
    } else if h > 232. {
        40.
    } else {
        0.
    };
    let content_h = 3. * row_h + 49. + if art_h > 0. { art_h + 10. } else { 0. };
    ui.spacing_mut().item_spacing.y = 4.;
    ui.add_space(((h - content_h) * 0.43).max(0.));
    if art_h > 0. {
        let (r, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), art_h), egui::Sense::hover());
        Art::Chat.draw(ui, r.center(), art_h * 1.27);
    }
    let (heading, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), 34.), egui::Sense::hover());
    center(
        ui,
        heading.center(),
        if quoted {
            "想了解这段话的哪一点？"
        } else if live {
            "想跟上哪段讨论？"
        } else {
            "想回顾哪部分？"
        },
        16.,
        true,
        INK,
    );
    ui.add_space(4.);
    let choices = if quoted {
        [
            ("解释一下这段话", "结合上下文，解释一下这段话的意思。"),
            (
                "前后还提到了什么？",
                "简述这段话前后的讨论，标出可以回听的原话。",
            ),
            (
                "后来有结论吗？",
                "这段话提到的事情后来有结论吗？请给出依据。",
            ),
        ]
    } else {
        prompts(live)
    };
    for ((title, q), symbol) in
        choices
            .into_iter()
            .zip(["list.bullet", "person.2", "bubble.left.and.bubble.right"])
    {
        let (row, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), row_h), egui::Sense::hover());
        let hit = target(ui, row, ("suggest", symbol));
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
        tile(
            ui,
            row,
            10,
            if hit.hovered() { PALE } else { WHITE },
            if hit.hovered() { TINT } else { LINE },
        );
        icon(ui, row.left_center() + vec2(22., 0.), symbol, 15., ACCENT);
        left(
            ui,
            row.left_center() + vec2(43., 0.),
            title,
            13.5,
            false,
            INK,
        );
        icon(
            ui,
            row.right_center() - vec2(20., 0.),
            "arrow.up.right",
            11.,
            MUTED,
        );
        if hit.clicked() {
            selected = Some(q);
        }
    }
    selected
}

fn picker_row(ui: &mut Ui, idx: usize, title: &str, detail: &str, active: bool) -> bool {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.), egui::Sense::hover());
    if !ui.is_rect_visible(row) {
        return false;
    }
    let hit = target(ui, row, ("pick", idx)).on_hover_text(title);
    tile(
        ui,
        row,
        12,
        if active || hit.hovered() { PALE } else { CLEAR },
        CLEAR,
    );
    clipped(
        ui,
        box_at(row.left() + 12., row.top() + 5., row.width() - 24., 23.),
        title,
        13.5,
        true,
        INK,
    );
    clipped(
        ui,
        box_at(row.left() + 12., row.top() + 28., row.width() - 24., 21.),
        detail,
        12.,
        false,
        MUTED,
    );
    hit.clicked()
}

const CALLED: &str = "有人提到我「";
const REQUEST: &str = "」。请结合前后发言，给我一句可以直接说的回复。";

pub(super) fn reply_prompt(line: &str) -> String {
    format!("{CALLED}{line}{REQUEST}")
}

// Keep the complete prompt in the conversation for subsequent turns and retries.
fn question_parts(q: &str) -> (Option<&str>, &str) {
    if let Some(line) = q.strip_prefix(CALLED).and_then(|s| s.strip_suffix(REQUEST)) {
        (Some(line), "帮我回答")
    } else {
        q.strip_prefix("> ")
            .and_then(|s| s.split_once("\n\n"))
            .map_or((None, q), |(a, b)| (Some(a), b))
    }
}

fn bubble(ui: &mut Ui, q: &str) {
    let (quote, t) = question_parts(q);
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        Frame::new()
            .fill(PALE)
            .corner_radius(12)
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                let max = ui.available_width() * 0.91;
                let w = if quote.is_none() {
                    ui.painter()
                        .layout(t.into(), font(14., false), INK, max)
                        .size()
                        .x
                        .ceil()
                        + 1.
                } else {
                    max
                };
                ui.set_width(w.min(max));
                ui.vertical(|ui| {
                    if let Some(quote) = quote {
                        let preview = format!("「{}」", quote.chars().take(54).collect::<String>());
                        ui.add(egui::Label::new(label(&preview, 12., false, MUTED)).wrap())
                            .on_hover_text(quote);
                    }
                    ui.add(
                        egui::Label::new(label(t, 14., false, INK).line_height(Some(21.)))
                            .wrap()
                            .selectable(true),
                    );
                });
            });
    });
    ui.add_space(4.);
}

fn seconds(s: &str) -> Option<u64> {
    let [h, m, s]: [&str; 3] = s.split(':').collect::<Vec<_>>().try_into().ok()?;
    if [h, m, s]
        .iter()
        .any(|v| v.len() != 2 || !v.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let (h, m, s) = (
        h.parse::<u64>().ok()?,
        m.parse::<u64>().ok()?,
        s.parse::<u64>().ok()?,
    );
    (m < 60 && s < 60).then_some(h * 3600 + m * 60 + s)
}

// Retain the exact place where the model cited a turn. An invalid timestamp is
// ordinary text, never a link to an unrelated nearby speaker.
fn inline_refs<'a>(s: &'a str, n: &Note) -> Vec<(&'a str, Vec<usize>)> {
    static TIME: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\[([0-9]{2}:[0-9]{2}:[0-9]{2})\]").unwrap()
    });
    let mut parts: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut last = 0;
    let mut seen = std::collections::HashSet::new();
    for m in TIME.captures_iter(s) {
        let Some(t) = seconds(&m[1]) else { continue };
        let i = n.lines.partition_point(|l| (l.start as u64) < t);
        if !n.lines.get(i).is_some_and(|l| l.start as u64 == t) {
            continue;
        }
        let token = m.get(0).unwrap();
        let before = &s[last..token.start()];
        // A claim may cite several adjacent turns. Keep a single marker,
        // with all distinct turns in their original order inside the bubble.
        if !parts.is_empty()
            && before
                .trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、'))
                .is_empty()
        {
            if seen.insert(i) {
                parts.last_mut().unwrap().1.push(i);
            }
        } else {
            seen.clear();
            seen.insert(i);
            parts.push((before, vec![i]));
        }
        last = token.end();
    }
    parts.push((&s[last..], vec![]));
    parts
}

fn answer(
    ui: &mut Ui,
    v: &str,
    n: &Note,
    out: &mut Option<Action>,
    excerpt: &mut Option<excerpt::Excerpt>,
) {
    let mut numbers = HashMap::new();
    for (row, raw) in v.lines().enumerate() {
        let mut s = raw.trim();
        if s.is_empty() {
            ui.add_space(1.);
            continue;
        }
        let heading = s.starts_with("# ") || s.starts_with("##");
        if heading {
            s = s.trim_start_matches('#').trim_start();
        }
        let bullet = s.strip_prefix("- ").or_else(|| s.strip_prefix("* "));
        let mut job = egui::text::LayoutJob::default();
        let mut hits = vec![];
        let mut strong = false;
        for (part, cite) in inline_refs(bullet.unwrap_or(s), n) {
            for (k, t) in part.split("**").enumerate() {
                if k > 0 {
                    strong = !strong;
                }
                let mut format = egui::TextFormat::simple(
                    font(if heading { 16. } else { 14.5 }, strong || heading),
                    INK,
                );
                format.line_height = Some(23.);
                if !t.is_empty() {
                    job.append(t, 0., format);
                }
            }
            if !cite.is_empty() {
                let next = numbers.len() + 1;
                let label = numbers.entry(cite.clone()).or_insert(next);
                let at = job.text.chars().count() + 1;
                let marker = format!("\u{a0}{label}\u{a0}");
                // The badge is painted below. Reserve its width without leaving
                // a second number behind when the citation moves to a new row.
                let mut format = egui::TextFormat::simple(font(11.5, true), CLEAR);
                format.line_height = Some(23.);
                format.valign = Align::Center;
                hits.push((at, cite, marker.chars().count() - 2, *label));
                job.append(&marker, 2., format);
            }
        }
        if job.text.is_empty() {
            continue;
        }
        ui.push_id(row, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 5.;
                if bullet.is_some() {
                    let (r, _) = ui.allocate_exact_size(vec2(8., 22.), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 2.5, ACCENT);
                }
                job.wrap.max_width = ui.available_width().max(40.);
                let galley = ui.fonts(|f| f.layout_job(job));
                let text = ui.add(egui::Label::new(galley.clone()).selectable(true));
                if !ui.is_rect_visible(text.rect) {
                    return;
                }
                for (at, sources, len, number) in hits {
                    let a = galley
                        .pos_from_ccursor(egui::text::CCursor {
                            index: at,
                            prefer_next_row: true,
                        })
                        .center();
                    let b = galley
                        .pos_from_ccursor(egui::text::CCursor::new(at + len))
                        .center();
                    let width = if a.y == b.y {
                        (b.x - a.x).max(7.)
                    } else {
                        len as f32 * 7.
                    };
                    let mid = text.rect.min
                        + vec2(
                            (a.x + width * 0.5).min(text.rect.width() - width * 0.5),
                            a.y,
                        );
                    let r = Rect::from_center_size(mid, vec2(width + 8., 20.));
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let source = &n.lines[sources[0]];
                    let hit = target(ui, r, ("cite", at, &source.id));
                    hit.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            format!("回听原话 {} · {} 段", stamp(source.start), sources.len()),
                        )
                    });
                    tile(
                        ui,
                        Rect::from_center_size(mid, vec2(r.width(), 16.)),
                        6,
                        if hit.hovered() { TINT } else { PALE },
                        CLEAR,
                    );
                    center(ui, mid, &number.to_string(), 11.5, true, ACCENT);
                    if hit.secondary_clicked() {
                        *out = Some(Action::Locate(source.id.clone()));
                    } else {
                        excerpt::citation(hit, n, &sources, excerpt);
                    }
                }
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn name_alerts_display_the_quote_without_changing_the_prompt() {
        let line = "小夏，周五能交付吗？";
        let prompt = reply_prompt(line);
        assert_eq!(question_parts(&prompt), (Some(line), "帮我回答"));
        let typed = "有人提到我「小夏」，说了什么？";
        assert_eq!(question_parts(typed), (None, typed));
        assert_eq!(
            question_parts("> 引用\n\n问题\n补充"),
            (Some("引用"), "问题\n补充")
        );
    }

    #[test]
    fn only_real_timestamps_link_to_transcript() {
        let mut n = Note::default();
        n.lines.push(Line {
            words: Default::default(),
            id: id(),
            speaker: "A".into(),
            text: "你好".into(),
            start: 2.7,
            end: 3.5,
        });
        let mut next = n.lines[0].clone();
        next.id = id();
        next.start = 4.;
        next.end = 6.;
        n.lines.push(next);
        assert_eq!(
            inline_refs("甲[00:00:02] [00:00:04]、[00:00:02]。乙[00:00:04]。", &n),
            [("甲", vec![0, 1]), ("。乙", vec![1]), ("。", vec![])]
        );
        let refs = inline_refs("问好[00:00:02][00:00:02]。未找到[01:05:49][链接]", &n);
        assert_eq!(
            refs,
            [("问好", vec![0]), ("。未找到[01:05:49][链接]", vec![])]
        );
    }
}
