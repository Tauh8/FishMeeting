use super::*;
use minutes::Lane;

// Each background worker owns one incident. Repeating the same failure must
// neither replace another worker's error nor undo the user's dismissal.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Source {
    Speech(bool),
    Minutes(Lane),
}

#[derive(Default)]
pub(super) struct Incidents(Vec<Incident>);

struct Incident {
    source: Source,
    reason: String,
    dismissed: bool,
}

impl Incidents {
    fn recover(&mut self, source: Source) {
        self.0.retain(|item| item.source != source);
    }

    fn update(&mut self, source: Source, reason: String) {
        if self
            .0
            .iter()
            .any(|i| i.source == source && i.reason == reason)
        {
            return;
        }
        self.recover(source);
        let dismissed = self
            .0
            .iter()
            .any(|i| i.dismissed && i.matches(source, &reason));
        self.0.push(Incident {
            source,
            reason,
            dismissed,
        });
    }

    fn dismiss(&mut self, source: Source) {
        if let Some(item) = self.0.iter().find(|i| i.source == source) {
            let reason = item.reason.clone();
            for i in self.0.iter_mut().filter(|i| i.matches(source, &reason)) {
                i.dismissed = true;
            }
        }
    }

    pub(super) fn current(&self) -> Option<(Source, String)> {
        let i = self.0.iter().rev().find(|i| !i.dismissed)?;
        let both = self
            .0
            .iter()
            .filter(|j| j.matches(i.source, &i.reason))
            .count()
            > 1;
        let title = match i.source {
            Source::Speech(_) if both => "豆包实时转写 · 电脑声音和麦克风",
            Source::Speech(true) => "豆包实时转写 · 麦克风",
            Source::Speech(false) => "豆包实时转写 · 电脑声音",
            Source::Minutes(_) if both => "会中纪要更新失败",
            Source::Minutes(Lane::Fast) => "当前话题更新失败",
            Source::Minutes(_) => "话题整理失败",
        };
        Some((i.source, format!("{title} · {}", i.reason)))
    }
}

impl Incident {
    fn matches(&self, source: Source, reason: &str) -> bool {
        std::mem::discriminant(&source) == std::mem::discriminant(&self.source)
            && self.reason == reason
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Watch,
    Call,
    Status,
    Background(Source),
}
#[derive(Clone, Copy)]
enum Command {
    Close,
    Resume,
    Reply,
    Reveal,
    Detail,
    Privacy,
    Configure(settings::Pane),
    Finish,
}

fn setup_for(message: &str) -> Option<(settings::Pane, &'static str)> {
    use settings::Pane;
    if message.contains("纪要朗读设置") {
        Some((Pane::Voice, "设置朗读"))
    } else if message.contains("录音导入设置") {
        Some((Pane::Files, "设置录音导入"))
    } else if message.contains("配置模型和密钥") || message.contains("配置会议助手") {
        Some((Pane::Providers, "配置模型"))
    } else if message.starts_with("豆包实时转写") && message.contains("API Key") {
        Some((Pane::Live, "检查转写设置"))
    } else {
        None
    }
}

// Keep the actionable cause in the card. Preserve the full message for details.
fn summary(body: &str, speech: bool) -> (String, bool) {
    let body = if speech {
        body.replace("。本地录音继续保存。", "。\n录音仍在保存。")
    } else {
        body.to_owned()
    };
    let compact = body.lines().take(3).collect::<Vec<_>>().join("\n");
    let mut text = compact.chars().take(72).collect::<String>();
    let more = text.len() < compact.len() || body.lines().count() > 3;
    if more {
        text.push('…');
    }
    (text, more)
}

impl App {
    pub(crate) fn clear_incidents(&mut self) {
        self.ui_state.incidents = Incidents::default();
    }
    pub(crate) fn live_minutes_result(&mut self, lane: Lane, failure: Option<String>) {
        let source = Source::Minutes(lane);
        if let Some(failure) = failure {
            self.ui_state.incidents.update(source, failure);
        } else {
            self.ui_state.incidents.recover(source);
        }
    }

    pub(crate) fn speech_notice(&mut self, mic: bool, reason: String) {
        let source = Source::Speech(mic);
        if reason == "转写已恢复" {
            let active = &mut self.ui_state.incidents.0;
            let was_visible = active.iter().any(|i| i.source == source && !i.dismissed);
            active.retain(|i| i.source != source || !i.reason.contains("正在重连"));
            if was_visible && active.is_empty() {
                self.feedback("转写已恢复");
            }
        } else {
            self.ui_state.incidents.update(source, reason);
        }
    }

    fn active_notice(&self) -> Option<(Kind, String)> {
        if let Some(hit) = self.watches.hits.front() {
            return Some((Kind::Watch, format!("{} · {}", hit.title(), hit.quote)));
        }
        if !self.alert.is_empty() {
            return Some((Kind::Call, format!("有人叫你 · {}", self.alert)));
        }
        // Import and retranscription already show progress at their trigger.
        if !self.status.is_empty() && !(self.busy && self.status.starts_with("正在转写")) {
            return Some((Kind::Status, self.status.clone()));
        }
        if self.ui_state.meeting_settings || self.ui_state.return_from_settings.is_some() {
            return None;
        }
        self.ui_state
            .incidents
            .current()
            .map(|(s, text)| (Kind::Background(s), text))
    }

    pub(super) fn show_notices(&mut self, ctx: &egui::Context) {
        if self.ui_state.dialog.is_some() || ctx.memory(|m| m.any_popup_open()) {
            return;
        }
        let Some((kind, message)) = self.active_notice() else {
            if let Some((message, at)) = &self.ui_state.success {
                if let Some(left) = Duration::from_secs(2).checked_sub(at.elapsed()) {
                    ctx.request_repaint_after(left);
                    success_notice(ctx, message);
                } else {
                    self.ui_state.success = None;
                }
            }
            return;
        };
        let attention = matches!(kind, Kind::Watch | Kind::Call);
        // A partial transcript can trigger a name before the final line triggers
        // a user-created watch. Acknowledge both only for the same utterance.
        let same_call = matches!(kind, Kind::Watch)
            && !self.alert.is_empty()
            && self.watches.hits.front().is_some_and(|h| {
                !h.quote.is_empty()
                    && (h.quote.starts_with(&self.alert) || self.alert.starts_with(&h.quote))
            });
        let can_reply = self.page == Page::Meeting
            && self
                .notes
                .get(self.selected)
                .is_some_and(|n| !self.ui_state.replies.contains_key(&n.id));
        let export = self.ui_state.exported.is_some() && message.starts_with("已导出 ");
        let privacy = (message.contains("录音")
            || message.contains("屏幕录制")
            || message.contains("系统音频"))
            && (message.contains("隐私与安全性")
                || message.contains("录音权限")
                || message.contains("屏幕录制权限"));
        let setup = setup_for(&message);
        let mut command = None;
        // Keep the document, tabs and send button stationary even when the
        // network drops. Leave the assistant composer reachable at the right.
        let screen = ctx.screen_rect();
        let left_side = self.page == Page::Meeting
            && self.ui_state.assistant
            && !self.ui_state.meeting_settings;
        let width = if left_side { 314. } else { 380. };
        let (anchor, offset) = if attention {
            (Align2::RIGHT_TOP, vec2(-16., TOP + 10.))
        } else if left_side {
            (Align2::LEFT_BOTTOM, vec2(RAIL + 14., -20.))
        } else {
            (Align2::CENTER_BOTTOM, vec2(RAIL * 0.5, -20.))
        };
        let width = f32::min(width, screen.width() - RAIL - 52.);
        let (title, body) = if attention
            || message.starts_with("豆包实时转写")
            || message.contains("失败 · ")
            || message.starts_with("会议助手 · ")
        {
            if message.starts_with("豆包实时转写") {
                message.rsplit_once(" · ").unwrap_or(("", &message))
            } else {
                message.split_once(" · ").unwrap_or(("", &message))
            }
        } else if export {
            ("已导出", message.trim_start_matches("已导出 "))
        } else {
            ("", message.as_str())
        };
        let (text, more) = summary(body, title.starts_with("豆包实时转写"));
        let mut actions = vec![];
        match kind {
            Kind::Watch => {
                if same_call && can_reply {
                    actions.push(("帮我回答", Command::Reply));
                }
                actions.push(("误报，继续提醒", Command::Resume));
            }
            Kind::Call if can_reply => actions.push(("帮我回答", Command::Reply)),
            Kind::Call => {}
            _ if export => actions.push(("显示文件", Command::Reveal)),
            _ if message.starts_with("检测到会议已结束")
                && self.stop.is_some()
                && !self.stopping =>
            {
                actions.push(("结束会议", Command::Finish));
            }
            _ if privacy => actions.push(("打开隐私设置", Command::Privacy)),
            _ => {
                if let Some((pane, name)) = setup {
                    actions.push((
                        if self.invitation.active() {
                            "查看邀请码"
                        } else {
                            name
                        },
                        Command::Configure(pane),
                    ));
                }
            }
        }
        if more
            || (!attention
                && !export
                && (matches!(kind, Kind::Background(_))
                    || message.contains("失败")
                    || message.contains("异常")
                    || message.contains("不足")
                    || message.contains("HTTP")))
        {
            actions.push(("查看详情", Command::Detail));
        }

        let area = egui::Area::new(Id::new("activity-notice"))
            .order(egui::Order::Middle)
            .movable(false)
            .anchor(anchor, offset)
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .fill(WHITE)
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(14)
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        let at = ui.cursor().min;

                        icon(
                            ui,
                            at + vec2(9., 11.),
                            if attention {
                                "bell.fill"
                            } else if export {
                                "checkmark.circle"
                            } else {
                                "info.circle"
                            },
                            17.,
                            if attention {
                                Color32::from_rgb(174, 100, 12)
                            } else {
                                ACCENT
                            },
                        );
                        let close = if matches!(kind, Kind::Watch) {
                            "结束本次提醒"
                        } else {
                            "关闭提示"
                        };
                        if glyph(ui, at + vec2(width - 9., 10.), "xmark", close, false) {
                            command = Some(Command::Close);
                        }
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.;
                            ui.add_space(28.);
                            ui.vertical(|ui| {
                                ui.set_width(width - 52.);
                                ui.spacing_mut().item_spacing.y = 5.;
                                if !title.is_empty() {
                                    ui.add(
                                        egui::Label::new(label(title, 14., true, INK)).truncate(),
                                    );
                                }
                                ui.add(
                                    egui::Label::new(
                                        label(
                                            &text,
                                            13.5,
                                            false,
                                            if title.is_empty() { INK } else { MUTED },
                                        )
                                        .line_height(Some(20.)),
                                    )
                                    .wrap(),
                                );
                                if !actions.is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 15.;
                                        for (name, action) in actions {
                                            if ui.link(label(name, 13., true, ACCENT)).clicked() {
                                                command = Some(action);
                                            }
                                        }
                                    });
                                }
                            });
                        });
                    });
            });
        if area.response.hovered()
            && !ctx.wants_keyboard_input()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            command = Some(Command::Close);
        }
        let Some(cmd) = command else { return };
        if matches!(cmd, Command::Detail) {
            self.dialog(Dialog::Notice, message);
            return;
        }
        if matches!(cmd, Command::Reply) {
            self.ui_state.assistant = true;
            self.ui_state.meeting_settings = false;
            self.ask_meeting(assistant::reply_prompt(&self.alert), None);
        }
        if same_call {
            self.alert.clear();
        }
        match kind {
            Kind::Watch => {
                if !self
                    .watches
                    .acknowledge(matches!(cmd, Command::Resume), self.clock.elapsed())
                {
                    self.status = "已有同名提醒或等待中的事件已满。".into();
                }
            }
            Kind::Call => self.alert.clear(),
            Kind::Status => self.status.clear(),
            Kind::Background(source) => self.ui_state.incidents.dismiss(source),
        }
        match cmd {
            Command::Configure(pane) => self.model_settings(pane),
            Command::Privacy => crate::platform::privacy(),
            Command::Finish => self.end_session(),
            Command::Reveal => {
                if let Some(path) = &self.ui_state.exported {
                    if let Err(e) = crate::platform::reveal(path) {
                        self.status = format!("打开保存位置失败，{e}");
                    }
                }
            }
            _ => {}
        }
    }
}
