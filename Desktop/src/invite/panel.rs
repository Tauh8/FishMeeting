use super::*;
use eframe::egui::{self, vec2, Button, Color32, Frame, RichText, Stroke, TextEdit, Ui};

const BLUE: Color32 = Color32::from_rgb(40, 88, 221);
const MUTED: Color32 = Color32::from_rgb(88, 103, 139);

impl Invitation {
    pub fn panel(&mut self, ui: &mut Ui, c: &mut Config, busy: bool) {
        let id = ui.make_persistent_id("fm-invite-code");
        let active = self.active();
        Frame::new()
            .fill(Color32::from_rgb(242, 246, 255))
            .corner_radius(16)
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(218, 228, 252)))
            .inner_margin(18)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(10., 9.);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(if active {
                            "正在使用邀请配置"
                        } else {
                            "使用邀请码"
                        })
                        .strong()
                        .size(16.)
                        .color(BLUE),
                    );
                    if active {
                        ui.label(
                            RichText::new(if self.remember {
                                "已在本机记住"
                            } else {
                                "本次有效"
                            })
                            .color(MUTED)
                            .size(12.),
                        );
                    }
                });
                if active {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("豆包语音  ·  {}", c.model));
                        if ui
                            .add_enabled(!busy, Button::new("退出邀请").corner_radius(9))
                            .clicked()
                        {
                            if let Err(e) = self.leave(c, &Self::file()) {
                                self.error = e.to_string()
                            }
                        }
                    });
                } else {
                    ui.label(
                        RichText::new("粘贴朋友分享的邀请码，直接使用语音转写和 AI 纪要。")
                            .color(MUTED)
                            .size(13.5),
                    );
                    if BUNDLE.trim().is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            let supplied = self.selected.is_some() || !self.bundle.is_empty();
                            ui.label(
                                RichText::new(if supplied {
                                    "已载入邀请文件"
                                } else {
                                    "首次使用请载入 profile.fm"
                                })
                                .size(13.)
                                .color(MUTED),
                            );
                            if ui
                                .add_enabled(
                                    !busy,
                                    egui::Button::new(if supplied {
                                        "更换文件"
                                    } else {
                                        "选择邀请文件"
                                    })
                                    .frame(false),
                                )
                                .clicked()
                            {
                                if let Some(file) = rfd::FileDialog::new()
                                    .add_filter("FishMeeting", &["fm"])
                                    .pick_file()
                                {
                                    match Self::read_bundle(&file) {
                                        Ok(text) => {
                                            self.selected = Some(text);
                                            self.error.clear();
                                            self.focus = true;
                                        }
                                        Err(_) => {
                                            self.error =
                                                "无法读取邀请文件，请选择有效的 profile.fm。".into()
                                        }
                                    }
                                }
                            }
                        });
                    }
                    let mut submit = false;
                    ui.horizontal(|ui| {
                        let w = (ui.available_width() - 103.).max(100.);
                        let response = ui.add_sized(
                            [w, 38.],
                            TextEdit::singleline(&mut self.input)
                                .id(id)
                                .char_limit(96)
                                .password(true)
                                .hint_text("粘贴 FM2- 开头的邀请码")
                                .margin(egui::Margin::symmetric(12, 9)),
                        );
                        if self.focus {
                            response.request_focus();
                            self.focus = false;
                        }
                        if response.changed() {
                            self.error.clear();
                        }
                        let ok = !busy && !self.input.trim().is_empty();
                        let enter =
                            response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let button =
                            Button::new(RichText::new("启用").color(Color32::WHITE).strong())
                                .fill(BLUE)
                                .corner_radius(10)
                                .min_size(vec2(92., 38.));
                        submit = ui.add_enabled(ok, button).clicked() || ok && enter;
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(
                            &mut self.remember,
                            RichText::new("在这台电脑上记住授权").color(MUTED).size(13.),
                        );
                        if self.remember {
                            ui.label(RichText::new("仅限这份配置").color(MUTED).size(12.));
                        } else {
                            ui.label(RichText::new("退出应用后失效").color(MUTED).size(12.));
                        }
                    });
                    if submit {
                        if let Err(e) = self.submit(c) {
                            self.error = e.to_string();
                            self.input.zeroize();
                            self.focus = true;
                        }
                        ui.ctx()
                            .data_mut(|data| data.remove::<egui::text_edit::TextEditState>(id));
                    }
                }
                if busy {
                    ui.small("当前任务结束后可以切换配置。");
                }
                if !self.error.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(Color32::from_rgb(169, 62, 25), &self.error);
                        if !self.active()
                            && cache::recorded(&Self::file())
                            && ui.link("清除记录").clicked()
                        {
                            if let Err(e) = self.leave(c, &Self::file()) {
                                self.error = e.to_string()
                            }
                        }
                    });
                }
            });
    }
}
