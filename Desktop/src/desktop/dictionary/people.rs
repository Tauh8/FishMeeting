use super::*;
pub(super) enum Operation {
    Create,
    Sample(String),
    Rename(String),
    Delete(String),
}
impl Operation {
    pub(super) fn title(&self) -> &str {
        match self {
            Self::Create => "添加声纹",
            Self::Sample(_) => "补充样本",
            Self::Rename(_) => "修改姓名",
            Self::Delete(_) => "删除声纹",
        }
    }
    pub(super) fn name(&self) -> &str {
        match self {
            Self::Create => "",
            Self::Sample(s) | Self::Rename(s) | Self::Delete(s) => s,
        }
    }
}
impl Dictionary {
    pub(super) fn people(&mut self, app: &mut App, ui: &mut Ui, r: Rect) {
        if !self.voice_opened {
            match voice::load() {
                Ok(data) => {
                    app.voices = data;
                    self.voice_error = None;
                }
                Err(e) => self.voice_error = Some(e.to_string()),
            }
            self.voice_opened = true;
        }
        let r = r.shrink2(vec2(((r.width() - 790.) / 2.).max(0.), 10.));
        let x = r.left();
        let y = r.top();
        icon(
            ui,
            pos2(x + 12., y + 18.),
            "person.wave.2.fill",
            23.,
            ACCENT,
        );
        left(ui, pos2(x + 37., y + 18.), "本机声纹库", 20., true, INK);
        if !app.voices.is_empty() {
            left(
                ui,
                pos2(x + 161., y + 18.),
                &format!("{} 人", app.voices.len()),
                13.,
                false,
                MUTED,
            );
        }
        if button(
            ui,
            box_at(r.right() - 110., y, 110., 36.),
            "add-voice",
            "＋ 添加声纹",
            true,
            self.voice_error.is_none(),
        ) {
            self.open(Sheet::Voice(Operation::Create));
        }
        left(
            ui,
            pos2(x, y + 64.),
            "可在完整转写中点发言人姓名登记声纹",
            14.,
            false,
            MUTED,
        );
        if let Some(err) = &self.voice_error {
            clipped(
                ui,
                box_at(x, y + 94., r.width() - 115., 34.),
                err,
                13.,
                false,
                RED,
            );
            if button(
                ui,
                box_at(r.right() - 100., y + 94., 100., 34.),
                "voice-retry",
                "重新加载",
                false,
                true,
            ) {
                self.voice_opened = false;
            }
            return;
        }
        let mut top = y + 95.;
        if !app.voices.is_empty() {
            search(
                ui,
                box_at(x, top, r.width(), 38.),
                "voice-search",
                &mut self.filter_people,
                "查找姓名",
            );
            top += 52.;
        }
        let q = self.filter_people.trim().to_lowercase();
        let names = app
            .voices
            .iter()
            .filter(|(s, _)| s.to_lowercase().contains(&q))
            .collect::<Vec<_>>();
        let h = if names.is_empty() {
            240.
        } else {
            (names.len() as f32 * 78. + 8.).min(r.bottom() - top - 48.)
        };
        let area = box_at(x, top, r.width(), h);
        line(ui, area.left_top(), area.right_top());
        if names.is_empty() {
            if app.voices.is_empty() {
                empty(
                    ui,
                    area,
                    "waveform",
                    "还没有声纹",
                    "添加单人录音，下次开会时识别发言人",
                );
            } else {
                empty(
                    ui,
                    area,
                    "magnifyingglass",
                    "没有找到这个人",
                    "试试其他名字",
                );
            }
        } else {
            let mut list = child(ui, area.shrink(4.), "people");
            list.spacing_mut().item_spacing.y = 0.;
            egui::ScrollArea::vertical().show_rows(&mut list, 78., names.len(), |ui, range| {
                for i in range {
                    let (name, samples) = names[i];
                    let (row, _) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 78.), egui::Sense::hover());
                    let mid = row.center().y;
                    let at = pos2(x + 39., mid);
                    ui.painter().circle_filled(at, 20., PALE);
                    center(
                        ui,
                        at,
                        &name.chars().take(1).collect::<String>(),
                        16.,
                        true,
                        ACCENT,
                    );
                    clipped(
                        ui,
                        box_at(x + 74., mid - 23., r.width() - 320., 24.),
                        name,
                        15.,
                        true,
                        INK,
                    );
                    left(
                        ui,
                        pos2(x + 74., mid + 13.),
                        &format!("{} / 5 段样本", samples.len()),
                        13.,
                        false,
                        MUTED,
                    );
                    for (j, title) in ["补充样本", "改名", "删除"].iter().enumerate() {
                        let b = box_at(
                            row.right() - [230., 129., 69.][j],
                            mid - 16.,
                            if j == 0 { 90. } else { 53. },
                            32.,
                        );
                        let hit = target(ui, b, ("voice", name, j));
                        if j == 0 || hit.hovered() {
                            tile(
                                ui,
                                b,
                                9,
                                if hit.hovered() { FAINT } else { WHITE },
                                if j == 0 { LINE } else { CLEAR },
                            );
                        }
                        center(ui, b.center(), title, 13., true, [INK, ACCENT, RED][j]);
                        if hit.clicked() {
                            self.open(Sheet::Voice(match j {
                                0 => Operation::Sample(name.clone()),
                                1 => Operation::Rename(name.clone()),
                                _ => Operation::Delete(name.clone()),
                            }));
                        }
                    }
                    if i + 1 < names.len() {
                        line(
                            ui,
                            row.left_bottom() + vec2(65., 0.),
                            row.right_bottom() - vec2(12., 0.),
                        );
                    }
                }
            });
        }
        icon(ui, pos2(x + 7., area.bottom() + 25.), "lock", 13., MUTED);
        left(
            ui,
            pos2(x + 23., area.bottom() + 25.),
            "ReDimNet2+   ·   声纹库只保留姓名和声音特征，不另存录音。",
            12.5,
            false,
            MUTED,
        );
    }
    pub(super) fn voice_sheet(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        op: &Operation,
    ) -> Result<bool> {
        let d = &mut self.draft;
        let working = d.extracting.is_some();
        let mut enter = false;
        let mut submit = false;
        let mut cancel = false;
        let original = op.name();
        let audio = matches!(op, Operation::Create | Operation::Sample(_));
        ui.add_enabled_ui(!working, |ui| {
            if matches!(op, Operation::Create | Operation::Rename(_)) {
                let response = sheets::edit(ui, &mut d.name, "发言人姓名", "voice-name");
                if d.focus {
                    response.request_focus();
                    d.focus = false;
                }
                enter = sheets::submitted(ui, &response);
                if response.changed() {
                    d.error.clear();
                }
            } else {
                ui.add(egui::Label::new(label(original, 16., true, INK)).truncate());
            }
            if audio {
                let text = d
                    .audio
                    .as_ref()
                    .and_then(|p| p.file_name()?.to_str())
                    .unwrap_or("选择单人录音");
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 48.), egui::Sense::hover());
                tile(ui, r, 11, PALE, CLEAR);
                icon(ui, r.left_center() + vec2(23., 0.), "waveform", 18., ACCENT);
                clipped(ui, r.shrink2(vec2(44., 0.)), text, 14., true, ACCENT);
                icon(ui, r.right_center() - vec2(22., 0.), "folder", 16., ACCENT);
                if target(ui, r, "sample-picker").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("单人录音", &["wav", "mp3", "m4a", "ogg", "flac"])
                        .pick_file()
                    {
                        d.audio = Some(path);
                        d.error.clear();
                    }
                }
                ui.label(label(
                    "使用开头最多 5 秒，请选至少 2 秒清晰的单人发言。",
                    13.,
                    false,
                    MUTED,
                ));
                if app.voices.get(original).is_some_and(|v| v.len() >= 5) {
                    ui.label(label("新样本将替换最早的一段。", 13., false, MUTED));
                }
            } else {
                ui.label(label(
                    if matches!(op, Operation::Delete(_)) {
                        "删除全部声纹样本，已有会议中的姓名会保留。"
                    } else {
                        "新姓名用于以后的识别。"
                    },
                    13.,
                    false,
                    MUTED,
                ));
            }
            ui.horizontal(|ui| {
                if working {
                    ui.spinner();
                    ui.label("正在提取声纹…");
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let delete = matches!(op, Operation::Delete(_));
                    let enabled = !d.name.trim().is_empty() && (!audio || d.audio.is_some());
                    submit = enabled
                        && (enter
                            || ui
                                .add(
                                    Button::new(label(
                                        if delete { "删除" } else { "保存" },
                                        14.,
                                        true,
                                        WHITE,
                                    ))
                                    .fill(if delete { RED } else { ACCENT })
                                    .min_size(vec2(84., 34.)),
                                )
                                .clicked());
                    if !enabled {
                        ui.add_enabled(false, Button::new("保存"));
                    }
                    cancel = ui.button("取消").clicked();
                });
            });
        });
        if cancel {
            return Ok(true);
        }
        let name = d.name.trim().to_string();
        if submit && !working {
            d.error.clear();
            if matches!(op, Operation::Create | Operation::Rename(_)) {
                voice::validate_name(&name)?;
                ensure!(
                    !app.voices.contains_key(&name),
                    "姓名已登记，请直接补充样本"
                );
            }
            if let Some(path) = d.audio.clone() {
                let (tx, rx) = channel();
                d.extracting = Some(rx);
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(voice::import_sample(&path).map_err(|e| e.to_string()));
                    ctx.request_repaint();
                });
            } else {
                let mut voices = voice::load()?;
                let old = voices
                    .remove(original)
                    .ok_or_else(|| anyhow::anyhow!("声纹不存在"))?;
                if matches!(op, Operation::Rename(_)) {
                    ensure!(!voices.contains_key(&name), "姓名已登记");
                    voices.insert(name, old);
                }
                voice::save(&voices)?;
                app.voices = voices;
                self.filter_people.clear();
                return Ok(true);
            }
        }
        if let Some(rx) = &d.extracting {
            let result = match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(false),
                Err(_) => Err("未能提取声纹".into()),
                Ok(result) => result,
            };
            d.extracting = None;
            let sample = result.map_err(anyhow::Error::msg)?;
            let mut voices = voice::load()?;
            ensure!(
                voices.contains_key(&name) == matches!(op, Operation::Sample(_)),
                "声纹库已发生变化，请重新选择"
            );
            voice::add_sample(&mut voices, &name, sample)?;
            voice::save(&voices)?;
            app.voices = voices;
            self.filter_people.clear();
            return Ok(true);
        }
        Ok(false)
    }
}
