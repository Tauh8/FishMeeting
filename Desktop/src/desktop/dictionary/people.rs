use super::*;
#[derive(Clone)]
pub(super) struct Candidate {
    key: String,
    title: String,
    name: String,
    line: Line,
}

// One usable excerpt per meeting and speaker. Do not merge equal numbered
// speakers from different sessions or track the room microphone as a person.
fn candidates(notes: &[Note], voices: &voice::Voices) -> Vec<Candidate> {
    let mut available = Vec::new();
    for n in notes.iter().filter(|n| !n.active && !n.lines.is_empty()) {
        if !library::track(&folder(&n.id), false).is_file() {
            continue;
        }
        let mut lines = n
            .lines
            .iter()
            .filter(|l| l.speaker != "我" && l.start >= 0. && l.end > l.start && l.end < 864000.)
            .collect::<Vec<_>>();
        lines.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut best = BTreeMap::<&str, &Line>::new();
        let mut previous = 0f64;
        for (i, &l) in lines.iter().enumerate() {
            let overlap =
                previous > l.start || lines.get(i + 1).is_some_and(|next| next.start < l.end);
            previous = previous.max(l.end);
            if overlap
                || l.end - l.start < 5.
                || l.speaker.trim().is_empty()
                || l.speaker == "其他人"
                || l.text.trim().is_empty()
                || voices.contains_key(n.speaker(&l.speaker))
            {
                continue;
            }
            if best
                .get(l.speaker.as_str())
                .is_none_or(|old| old.end - old.start < l.end - l.start)
            {
                best.insert(&l.speaker, l);
            }
        }
        let mut picks = best.into_values().collect::<Vec<_>>();
        picks.sort_by(|a, b| a.start.total_cmp(&b.start));
        for l in picks {
            available.push(Candidate {
                key: n.id.clone(),
                title: format!(
                    "{}  ·  {}  ·  {}",
                    date(n.started, ""),
                    n.title,
                    stamp(l.start)
                ),
                name: n.names.get(&l.speaker).cloned().unwrap_or_default(),
                line: l.clone(),
            });
        }
    }
    available
}

pub(super) enum Operation {
    Meeting(Box<Candidate>),
    Create,
    Storage,
    Sample(String),
    Rename(String),
    Delete(String),
}
impl Operation {
    pub(super) fn title(&self) -> &str {
        match self {
            Self::Create => "添加声纹",
            Self::Storage => "录音上传设置",
            Self::Meeting(_) => "登记会议声纹",
            Self::Sample(_) => "更换录音",
            Self::Rename(_) => "修改姓名",
            Self::Delete(_) => "删除声纹",
        }
    }
    pub(super) fn name(&self) -> &str {
        match self {
            Self::Create | Self::Storage => "",
            Self::Meeting(c) => &c.name,
            Self::Sample(s) | Self::Rename(s) | Self::Delete(s) => s,
        }
    }
}
fn speech_key(app: &App, file: bool) -> &str {
    if (file || app.config.speech.trim().is_empty()) && !app.config.file_key.trim().is_empty() {
        app.config.file_key.trim()
    } else {
        app.config.speech.trim()
    }
}

impl Dictionary {
    pub(super) fn people(&mut self, app: &mut App, ui: &mut Ui, r: Rect) {
        if let Some(p) = app.player.take_if(|p| p.finished()) {
            self.preview_voice = None;
            if let Some(e) = p.failure() {
                app.status = e.into();
            }
        }
        let distinct = !app.config.file_key.trim().is_empty()
            && !app.config.speech.trim().is_empty()
            && app.config.file_key.trim() != app.config.speech.trim();
        if !distinct {
            self.file_voices = false;
        }
        let revision = (app.notes.len(), app.voices.len());
        if !self.voice_opened || self.voice_revision != revision {
            self.legacy_names = voice::legacy_names();
            match voice::load(speech_key(app, self.file_voices)) {
                Ok(data) => {
                    app.voices = data;
                    self.voice_error = None;
                }
                Err(e) => {
                    app.voices.clear();
                    self.voice_error = Some(e.to_string());
                }
            }
            self.pending_voices = candidates(&app.notes, &app.voices);
            self.show_pending = app.voices.is_empty() && !self.pending_voices.is_empty();
            self.voice_revision = (app.notes.len(), app.voices.len());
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
        left(ui, pos2(x + 37., y + 18.), "火山引擎声纹库", 20., true, INK);
        if button(
            ui,
            box_at(r.right() - 230., y, 110., 36.),
            "voice-tos",
            "上传设置",
            false,
            true,
        ) {
            self.open(Sheet::Voice(Operation::Storage));
            match voice::Storage::read() {
                Ok(tos) => self.draft.tos = tos,
                Err(_) => self.draft.error = "无法读取上传设置，请重新配置".into(),
            }
        }
        let configured = !speech_key(app, self.file_voices).is_empty();
        if distinct {
            for (i, title) in ["实时转写", "录音导入"].iter().enumerate() {
                if button(
                    ui,
                    box_at(r.right() - 210. + i as f32 * 106., y + 48., 104., 34.),
                    ("voice-scope", i),
                    title,
                    self.file_voices == (i == 1),
                    true,
                ) && self.file_voices != (i == 1)
                {
                    self.file_voices = i == 1;
                    self.voice_opened = false;
                    self.filter_people.clear();
                    ui.ctx().request_repaint();
                    return;
                }
            }
        }
        if button(
            ui,
            box_at(r.right() - 110., y, 110., 36.),
            "add-voice",
            if configured {
                "＋ 添加声纹"
            } else {
                "配置语音"
            },
            true,
            self.voice_error.is_none(),
        ) {
            if configured {
                self.open(Sheet::Voice(Operation::Create));
            } else {
                app.go(Page::Settings);
                app.ui_state.settings = 1;
                app.ui_state.services.pane = if app.invitation.active() {
                    settings::Pane::Invite
                } else {
                    settings::Pane::Live
                };
                return;
            }
        }
        for (index, title) in [
            format!("已登记  {}", app.voices.len()),
            format!("待确认  {}", self.pending_voices.len()),
        ]
        .iter()
        .enumerate()
        {
            let selected = self.show_pending == (index == 1);
            let rect = box_at(x + index as f32 * 114., y + 48., 108., 34.);
            let hit = target(ui, rect, ("voices-tab", index));
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
            if selected || hit.hovered() {
                tile(ui, rect, 8, if selected { PALE } else { HOVER }, CLEAR);
            }
            center(
                ui,
                rect.center(),
                title,
                14.,
                selected,
                if selected { ACCENT } else { MUTED },
            );
            if hit.clicked() {
                self.show_pending = index == 1;
                self.filter_people.clear();
                self.preview_voice = None;
                app.player = None;
            }
        }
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
        let hint = if !configured {
            "请先配置豆包语音 API Key"
        } else if app.invitation.active() {
            "当前使用共享语音密钥，登记和删除会影响共享账户"
        } else if self.file_voices || app.config.speech.trim().is_empty() {
            "当前声纹用于录音文件识别，流式识别使用实时转写密钥"
        } else if !app.config.live_asr.text.speakers || app.config.live_asr.delay == "low" {
            "实时匹配需要开启「区分说话人」，并选择「均衡」或「高精度」"
        } else if self
            .legacy_names
            .iter()
            .any(|n| !app.voices.contains_key(n))
        {
            "旧声纹需要重新登记，可在添加时选用原姓名"
        } else {
            ""
        };
        if !hint.is_empty() {
            clipped(ui, box_at(x, top, r.width(), 24.), hint, 13., false, MUTED);
            top += 34.;
        }
        if self.show_pending || !app.voices.is_empty() {
            search(
                ui,
                box_at(x, top, r.width(), 38.),
                "voice-search",
                &mut self.filter_people,
                if self.show_pending {
                    "查找发言人或会议"
                } else {
                    "查找姓名"
                },
            );
            top += 52.;
        }
        let q = self.filter_people.trim().to_lowercase();
        if self.show_pending {
            let rows = self
                .pending_voices
                .iter()
                .filter(|p| {
                    q.is_empty()
                        || p.title.to_lowercase().contains(&q)
                        || p.line.speaker.contains(&q)
                        || p.name.to_lowercase().contains(&q)
                })
                .collect::<Vec<_>>();
            let area = box_at(x, top, r.width(), r.bottom() - top);
            if rows.is_empty() {
                empty(
                    ui,
                    area,
                    "waveform",
                    "没有可登记的片段",
                    "需要至少 5 秒的独立发言",
                );
                return;
            }
            let mut list = child(ui, area, "pending-voices");
            list.spacing_mut().item_spacing.y = 0.;
            let mut register = None;
            egui::ScrollArea::vertical().show_rows(&mut list, 79., rows.len(), |ui, range| {
                for i in range {
                    let c = rows[i];
                    let l = &c.line;
                    let (row, _) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 79.), egui::Sense::hover());
                    let y = row.center().y;
                    line(ui, row.left_top(), row.right_top());
                    icon(ui, pos2(x + 19., y), "waveform", 18., ACCENT);
                    clipped(
                        ui,
                        box_at(x + 45., y - 25., row.width() - 220., 24.),
                        if c.name.is_empty() {
                            &l.speaker
                        } else {
                            &c.name
                        },
                        15.,
                        true,
                        INK,
                    );
                    clipped(
                        ui,
                        box_at(x + 45., y + 2., row.width() - 220., 22.),
                        &c.title,
                        12.5,
                        false,
                        MUTED,
                    );
                    let playing =
                        self.preview_voice.as_deref() == Some(&l.id) && app.player.is_some();
                    if button(
                        ui,
                        box_at(row.right() - 151., y - 16., 66., 32.),
                        ("preview", i),
                        if playing { "停止" } else { "试听" },
                        false,
                        true,
                    ) {
                        app.reader.stop();
                        app.player = None;
                        self.preview_voice = None;
                        if !playing {
                            let (start, duration) = voice::interval(l);
                            match audio::Playback::start(
                                folder(&c.key),
                                start,
                                false,
                                Some(duration),
                            ) {
                                Ok(p) => {
                                    app.player = Some(p);
                                    self.preview_voice = Some(l.id.clone());
                                }
                                Err(e) => app.status = e.to_string(),
                            }
                        }
                    }
                    if button(
                        ui,
                        box_at(row.right() - 74., y - 16., 66., 32.),
                        ("confirm", i),
                        "登记",
                        true,
                        !app.busy && configured,
                    ) {
                        register = Some(c.clone());
                    }
                }
            });
            if let Some(c) = register {
                self.open(Sheet::Voice(Operation::Meeting(Box::new(c))));
            }
            return;
        }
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
                    let (name, cloud_id) = names[i];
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
                        &format!("声纹 ID  {}", &cloud_id[..8]),
                        13.,
                        false,
                        MUTED,
                    );
                    if target(
                        ui,
                        box_at(x + 74., mid + 2., 142., 24.),
                        ("copy-voice", name),
                    )
                    .on_hover_text("复制完整声纹 ID")
                    .clicked()
                    {
                        ui.ctx().copy_text(cloud_id.clone());
                        app.status = "声纹 ID 已复制".into();
                    }
                    for (j, title) in ["更换录音", "改名", "删除"].iter().enumerate() {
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
    }
    pub(super) fn voice_sheet(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        op: &Operation,
    ) -> Result<bool> {
        use crate::desktop::panels::{segmented_setting, setting};
        use voice::{Change, Sample};
        let d = &mut self.draft;
        if matches!(op, Operation::Storage) || d.editing_storage {
            ui.label(label("本地录音通过火山引擎 TOS 私有桶中转，登记后清理临时文件。录音链接和已有声纹 ID 可直接使用。",13.,false,MUTED));
            setting(ui, "存储桶", &mut d.tos.bucket, false, "私有桶名称");
            setting(ui, "地域", &mut d.tos.region, false, "cn-beijing");
            setting(ui, "Access Key ID", &mut d.tos.access, true, "TOS 访问密钥");
            setting(ui, "Secret Key", &mut d.tos.secret, true, "TOS 密钥");
            ui.label(label(
                "密钥仅保存在本机，请使用仅能读写和删除 fishmeeting/voice/ 下对象的子账号。",
                12.,
                false,
                MUTED,
            ));
            ui.horizontal(|ui|{
                ui.hyperlink_to("打开 TOS 控制台","https://console.volcengine.com/tos");
                ui.hyperlink_to("声纹服务文档","https://docs.volcengine.com/docs/doubao-voice/voice-print-registration-management-api?lang=zh");
            });
            let done = ui
                .horizontal(|ui| -> Result<bool> {
                    if ui.button("清除本机配置").clicked() {
                        voice::Storage::clear()?;
                        return Ok(true);
                    }
                    if ui.button("取消").clicked() {
                        return Ok(true);
                    }
                    if ui.add(primary("保存")).clicked() {
                        d.tos.save()?;
                        return Ok(true);
                    }
                    Ok(false)
                })
                .inner?;
            if done && d.editing_storage {
                d.editing_storage = false;
                d.error.clear();
                return Ok(false);
            }
            return Ok(done);
        }
        if let Some(rx) = &d.extracting {
            let result = match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("正在更新火山引擎声纹库…");
                    });
                    return Ok(false);
                }
                Err(_) => Err("声纹请求中断".into()),
                Ok(v) => v,
            };
            d.extracting = None;
            self.voice_opened = false;
            app.voices = result.map_err(anyhow::Error::msg)?;
            if let Operation::Meeting(c) = op {
                if let Some(n) = app.notes.iter_mut().find(|n| n.id == c.key) {
                    n.names
                        .insert(c.line.speaker.clone(), d.name.trim().to_owned());
                    let _ = app.writer.send(n.clone());
                    app.dirty = true;
                }
            }
            self.filter_people.clear();
            app.status = "声纹库已更新".into();
            return Ok(true);
        }
        let original = op.name();
        let audio = matches!(op, Operation::Create | Operation::Sample(_));
        if audio {
            let old = d.source_tab;
            let sources: &[&str] = if matches!(op, Operation::Create) {
                &["本地录音", "录音链接", "声纹 ID"]
            } else {
                &["本地录音", "录音链接"]
            };
            segmented_setting(ui, "来源", sources, &mut d.source_tab);
            if old != d.source_tab {
                d.error.clear();
                d.source_link.clear();
                d.consent = false;
            }
        }
        let link = audio && d.source_tab == 2;
        if let Operation::Meeting(c) = op {
            ui.label(label(&c.title, 13., false, MUTED));
            ui.add(egui::Label::new(c.line.text.as_str()).truncate());
        }
        if !link
            && matches!(
                op,
                Operation::Create | Operation::Meeting(_) | Operation::Rename(_)
            )
        {
            let response = sheets::edit(ui, &mut d.name, "发言人姓名", "voice-name");
            if d.focus {
                response.request_focus();
                d.focus = false;
            }
            if response.changed() {
                d.error.clear();
            }
            if !matches!(op, Operation::Rename(_)) && d.name.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for name in self
                        .legacy_names
                        .iter()
                        .filter(|n| !app.voices.contains_key(*n))
                        .take(5)
                    {
                        if ui.small_button(name).clicked() {
                            d.name = name.clone();
                        }
                    }
                });
            }
        } else if !link {
            ui.label(label(original, 16., true, INK));
        }
        if audio {
            match d.source_tab {
                0 => {
                    let text = d
                        .audio
                        .as_ref()
                        .and_then(|p| p.file_name()?.to_str())
                        .unwrap_or("选择单人录音");
                    let (r, _) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 48.), egui::Sense::hover());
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
                            d.consent = false;
                        }
                    }
                    ui.label(label("至少 5 秒，截取开头最多 30 秒。", 13., false, MUTED));
                }
                1 => {
                    setting(
                        ui,
                        "HTTPS 链接",
                        &mut d.source_link,
                        true,
                        "5～30 秒的 WAV、PCM 或 MP3",
                    );
                }
                _ => {
                    setting(
                        ui,
                        "声纹 ID",
                        &mut d.source_link,
                        false,
                        "当前豆包账户的 SpeakId",
                    );
                    ui.label(label(
                        "关联已有声纹，姓名从火山引擎读取。",
                        13.,
                        false,
                        MUTED,
                    ));
                }
            }
        }
        let enroll = (!link && audio) || matches!(op, Operation::Meeting(_));
        if enroll {
            if matches!(op, Operation::Meeting(_)) {
                ui.label(label("只上传所选发言，最长 30 秒。", 13., false, MUTED));
            }
            if d.source_tab == 0 && ui.link("配置 TOS 私有桶").clicked() {
                d.editing_storage = true;
                d.error.clear();
                d.tos = voice::Storage::read()?;
                return Ok(false);
            }
            if app.invitation.active() {
                ui.label("当前使用共享语音账户");
            }
            ui.checkbox(
                &mut d.consent,
                "已获本人同意，将姓名和录音交给火山引擎登记声纹",
            );
        }
        let deleting = matches!(op, Operation::Delete(_));
        if deleting {
            ui.label(label(
                "删除云端声纹会影响同一账户下的设备，历史会议的姓名保留。",
                13.,
                false,
                MUTED,
            ));
        }
        let allowed = (link || !d.name.trim().is_empty())
            && (!enroll || d.consent)
            && (!audio
                || if d.source_tab == 0 {
                    d.audio.is_some()
                } else {
                    !d.source_link.trim().is_empty()
                });
        let mut unlink = false;
        let mut cancel = false;
        let mut submit = false;
        ui.horizontal(|ui| {
            if deleting {
                unlink = ui.button("仅从本机移除").clicked();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                submit = ui
                    .add_enabled(
                        allowed,
                        primary(if deleting {
                            "删除云端声纹"
                        } else if link {
                            "关联声纹"
                        } else if enroll {
                            "确认登记"
                        } else {
                            "保存"
                        }),
                    )
                    .clicked();
                cancel = ui.button("取消").clicked();
            });
        });
        if cancel {
            return Ok(true);
        }
        if submit || unlink {
            let key = speech_key(app, self.file_voices).to_string();
            let name = d.name.trim().to_owned();
            let action = match op {
                Operation::Storage => unreachable!(),
                Operation::Delete(n) if unlink => Change::Unlink(n.clone()),
                Operation::Delete(n) => Change::Delete(n.clone()),
                Operation::Rename(n) => Change::Rename(n.clone(), name),
                Operation::Meeting(c) => Change::Register {
                    name,
                    sample: Sample::Meeting(c.key.clone(), c.line.clone()),
                    replace: false,
                },
                _ if link => Change::Link(d.source_link.clone()),
                _ => {
                    let sample = if d.source_tab == 1 {
                        Sample::Url(d.source_link.clone())
                    } else if let Some(path) = d.audio.clone() {
                        Sample::File(path)
                    } else {
                        return Ok(false);
                    };
                    Change::Register {
                        name,
                        sample,
                        replace: matches!(op, Operation::Sample(_)),
                    }
                }
            };
            d.error.clear();
            let (tx, rx) = channel();
            d.extracting = Some(rx);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(voice::change(&key, action).map_err(|e| e.to_string()));
                ctx.request_repaint();
            });
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_clean_excerpt_per_meeting_and_speaker() {
        let mut n = Note::new("校验", "");
        let turn = |who: &str, start: f64, end: f64| Line {
            speaker: who.into(),
            id: id(),
            start,
            end,
            text: "讨论".into(),
            words: Default::default(),
        };
        n.lines = vec![
            turn("我", 0., 5.),
            turn("A", 0., 4.),
            turn("B", 5., 6.),
            turn("A", 7., 14.),
            turn("C", 15., 21.),
            turn("D", 18., 23.),
            turn("其他人", 25., 31.),
        ];
        assert!(candidates(&[n.clone()], &Default::default()).is_empty());
        let dir = folder(&n.id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("system.wav"), [0u8; 128]).unwrap();
        let rows = candidates(&[n.clone()], &Default::default());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].line.speaker, "A");
        assert_eq!(voice::interval(&rows[0].line), (7., 7.));
        n.names.insert("A".into(), "成员甲".into());
        assert!(candidates(
            &[n],
            &BTreeMap::from([("成员甲".into(), crate::model::id())])
        )
        .is_empty());
    }
}
