use super::*;
use crate::materials::{self, Material};

impl App {
    pub(super) fn materials_panel(&mut self, ui: &mut Ui) -> bool {
        let i = self.selected;
        let n = &self.notes[i];
        let active = self.ui_state.loading_files.is_some();
        let chat = self.config.for_lane("chat");
        let minutes = self.config.for_lane("minutes");
        let mut lanes = vec![("会议助手", &chat), ("会后纪要", &minutes)];
        let slow = self.config.for_lane("slow");
        if n.active {
            lanes.push(("话题整理", &slow));
        }
        let mut remove = None;
        if !n.materials.is_empty() {
            egui::ScrollArea::vertical()
                .max_height(188.)
                .show(ui, |ui| {
                    for (j, f) in n.materials.iter().enumerate() {
                        let (r, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 42.),
                            egui::Sense::hover(),
                        );
                        icon(ui, r.left_center() + vec2(12., 0.), "doc.text", 17., ACCENT);
                        clipped(
                            ui,
                            box_at(r.left() + 33., r.top(), r.width() - 75., 21.),
                            &f.name,
                            14.,
                            true,
                            INK,
                        );
                        left(
                            ui,
                            r.left_center() + vec2(33., 12.),
                            &format!("{}   ·   {} KB", stamp(f.at), f.bytes.div_ceil(1024)),
                            12.,
                            false,
                            MUTED,
                        );
                        if !active
                            && !self.busy
                            && ui
                                .push_id(j, |ui| {
                                    glyph(
                                        ui,
                                        r.right_center() - vec2(16., 0.),
                                        "xmark",
                                        "移除材料",
                                        false,
                                    )
                                })
                                .inner
                        {
                            remove = Some(j);
                        }
                    }
                });
        }
        ui.label(label("PDF、Word、PPT、表格、文本或图片", 14., false, MUTED));
        let blocked = lanes
            .iter()
            .filter(|(_, route)| {
                if n.materials.is_empty() {
                    !materials::TYPES
                        .iter()
                        .any(|ext| materials::supports(route, &format!("f.{ext}")))
                } else {
                    materials::warning(route, &n.materials).is_some()
                }
            })
            .map(|(name, _)| *name)
            .collect::<Vec<_>>();
        let unavailable = blocked.len() == lanes.len() && n.materials.is_empty();
        if !blocked.is_empty() {
            let message = if unavailable {
                "当前模型不支持文件上传，仅可使用基础功能。".into()
            } else {
                format!(
                    "{}不支持{}，将仅使用可读取的内容。",
                    blocked.join("、"),
                    if n.materials.is_empty() {
                        "文件上传"
                    } else {
                        "部分材料"
                    }
                )
            };
            ui.label(label(&message, 13., false, Color32::from_rgb(154, 90, 10)));
        }
        if !blocked.is_empty() || self.ui_state.material_message == materials::UNSUPPORTED {
            if ui.link("切换模型").clicked() {
                self.ui_state.assistant = true;
                self.ui_state.chat.history = false;
                self.ui_state.chat.open_models = true;
                return true;
            }
        }
        if !self.ui_state.material_message.is_empty() {
            ui.label(label(&self.ui_state.material_message, 13., false, ACCENT));
        }
        if active {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("正在添加材料…");
            });
        } else if ui
            .add_enabled(
                !unavailable && !self.busy && !self.stopping,
                primary("＋ 添加材料"),
            )
            .clicked()
        {
            if let Some(paths) = rfd::FileDialog::new()
                .add_filter("会议材料", materials::TYPES)
                .pick_files()
            {
                let supported = paths.iter().all(|p| {
                    lanes
                        .iter()
                        .any(|(_, c)| materials::supports(c, &p.to_string_lossy()))
                });
                if !supported {
                    self.ui_state.material_message = materials::UNSUPPORTED.into();
                    return false;
                }
                let at = if n.active {
                    self.clock.elapsed()
                } else {
                    n.lines.last().map_or(0., |l| l.end)
                };
                let key = n.id.clone();
                let old = n.materials.clone();
                let send = self.tx.clone();
                let ctx = ui.ctx().clone();
                self.ui_state.loading_files = Some(key.clone());
                self.ui_state.material_message.clear();
                std::thread::spawn(move || {
                    let result = materials::import(&key, old, paths, at).map_err(|e| e.to_string());
                    let _ = send.send(Event::Materials(key, result));
                    ctx.request_repaint();
                });
            }
        }
        if !unavailable {
            ui.label(label(
                "提问和整理纪要时，材料会发送给对应的模型。",
                12.5,
                false,
                MUTED,
            ));
        }
        if let Some(j) = remove {
            let n = &mut self.notes[i];
            if let Err(e) = n.materials[j].unlink(&n.id) {
                self.ui_state.material_message = e.to_string();
                return false;
            }
            n.materials.remove(j);
            self.ui_state.material_message.clear();
            self.dirty = true;
            self.flush();
        }
        false
    }

    pub(crate) fn received_files(&mut self, key: String, result: Result<Vec<Material>, String>) {
        self.ui_state.loading_files = None;
        let Some(i) = self.notes.iter().position(|n| n.id == key) else {
            return;
        };
        self.ui_state.material_message = match result {
            Err(e) => e,
            Ok(files) => {
                let count = files.len();
                self.notes[i].materials.extend(files);
                let _ = self.writer.send(self.notes[i].clone());
                format!("已添加 {count} 份材料")
            }
        };
        if !matches!(self.ui_state.dialog, Some(Dialog::Materials)) {
            self.status = self.ui_state.material_message.clone();
        }
        if self.ui_state.finish_after_files {
            self.busy = false;
            self.ui_state.finish_after_files = false;
            self.finish_document();
        }
    }
}
