#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod audio;
mod link;
mod model;
mod service;
mod voice;
mod window;
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui::{self, Color32, RichText, TextureHandle, Vec2};
use model::*;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

enum Event {
    Voices(
        String,
        Result<std::collections::BTreeMap<String, String>, String>,
    ),
    Notice(String),
    Draft(bool, String),
    Line(bool, Line),
    Photo(Photo),
    Stopped,
    Response(String, String, Result<String, String>),
    Imported(Result<(Note, PathBuf), String>),
    Windows(Vec<window::Window>),
    SavedError(String),
}
#[derive(PartialEq, Copy, Clone)]
enum Page {
    Home,
    Meeting,
    Settings,
    Tasks,
}
struct App {
    notes: Vec<Note>,
    selected: usize,
    config: Config,
    page: Page,
    title: String,
    project: String,
    query: String,
    mic: bool,
    stop: Option<Arc<AtomicBool>>,
    stopping: bool,
    status: String,
    drafts: [String; 2],
    tx: Sender<Event>,
    rx: Receiver<Event>,
    writer: Sender<Note>,
    saver: Option<std::thread::JoinHandle<()>>,
    dirty: bool,
    last_save: Instant,
    last_ai: Instant,
    busy: bool,
    asked: usize,
    question: String,
    tab: usize,
    windows: Vec<window::Window>,
    window: Option<window::Window>,
    last_scan: Instant,
    last_prompt: Option<isize>,
    meeting_prompt: Option<window::Window>,
    alert: String,
    last_alert: Instant,
    share: Option<link::Share>,
    with_audio: bool,
    qr: Option<TextureHandle>,
    images: HashMap<String, TextureHandle>,
    player: Option<(rodio::OutputStream, rodio::Sink)>,
    rename: Option<(String, String, Line)>,
    voices: voice::Voices,
}
fn main() -> eframe::Result<()> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--self-test")) {
        // Exercise the packaged EXE, model, and home layout without capturing user audio.
        if voice::self_test().is_err() {
            std::process::exit(21);
        }
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx);
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.home(ui));
        });
        if app.mic || output.shapes.is_empty() {
            std::process::exit(22);
        }
        return Ok(());
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!(
        "../../Support/Brand/FishMeeting-Icon.png"
    ))
    .ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1120., 780.])
        .with_min_inner_size([820., 600.]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon)
    }
    eframe::run_native(
        "FishMeeting",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|ctx| Ok(Box::new(App::new(&ctx.egui_ctx)))),
    )
}
impl App {
    fn new(ctx: &egui::Context) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\msyh.ttc") {
            fonts
                .font_data
                .insert("yahei".into(), egui::FontData::from_owned(data).into());
            for f in fonts.families.values_mut() {
                f.insert(0, "yahei".into());
            }
        }
        ctx.set_fonts(fonts);
        ctx.set_pixels_per_point(ctx.pixels_per_point().max(1.15));
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(12., 12.);
        style.spacing.button_padding = Vec2::new(14., 8.);
        style.visuals.selection.bg_fill = Color32::from_rgb(60, 91, 225);
        ctx.set_style(style);
        let config = std::fs::read(root().join("settings.json"))
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        let (tx, rx) = channel();
        let (writer, incoming) = channel::<Note>();
        let msg = tx.clone();
        let saver = std::thread::spawn(move || {
            for n in incoming {
                if let Err(e) = n.save() {
                    let _ = msg.send(Event::SavedError(e.to_string()));
                }
            }
        });
        let then = Instant::now() - Duration::from_secs(30);
        Self {
            config,
            notes: Note::load_all(),
            selected: 0,
            page: Page::Home,
            title: String::new(),
            project: String::new(),
            query: String::new(),
            mic: false,
            stop: None,
            stopping: false,
            status: String::new(),
            drafts: Default::default(),
            tx,
            rx,
            writer,
            saver: Some(saver),
            dirty: false,
            last_save: then,
            last_ai: Instant::now(),
            busy: false,
            asked: 0,
            question: String::new(),
            tab: 0,
            windows: vec![],
            window: None,
            last_scan: then,
            last_prompt: None,
            meeting_prompt: None,
            alert: String::new(),
            last_alert: then,
            share: None,
            with_audio: false,
            qr: None,
            images: HashMap::new(),
            player: None,
            rename: None,
            voices: voice::load().unwrap_or_default(),
        }
    }
    fn flush(&mut self) {
        if !self.dirty {
            return;
        }
        if let Some(n) = self.notes.get(self.selected) {
            if let Some(share) = &self.share {
                *share.snapshot.write().unwrap() = n.clone()
            }
            let _ = self.writer.send(n.clone());
        }
        self.last_save = Instant::now();
        self.dirty = false;
    }
    fn open(&mut self, index: usize) {
        self.flush();
        self.share = None;
        self.qr = None;
        self.with_audio = false;
        self.rename = None;
        self.images.clear();
        self.player = None;
        self.selected = index;
        self.page = Page::Meeting;
        self.tab = 0;
        self.asked = 0;
        self.alert.clear();
        self.question.clear();
    }
    fn start(&mut self) {
        self.flush();
        let mut n = Note::new(&self.title, &self.project);
        n.active = true;
        if let Err(e) = n.save() {
            self.status = e.to_string();
            return;
        }
        self.title.clear();
        self.status.clear();
        self.drafts = Default::default();
        let flag = Arc::new(AtomicBool::new(false));
        audio::record(
            n.clone(),
            self.config.clone(),
            self.mic,
            flag.clone(),
            self.tx.clone(),
        );
        if let Some(w) = self.window.take() {
            window::watch(w, flag.clone(), self.tx.clone());
        }
        self.notes.insert(0, n);
        self.open(0);
        self.tab = 1;
        self.stop = Some(flag);
        self.stopping = false;
        self.mic = false;
        self.last_ai = Instant::now();
        self.asked = 0;
        self.meeting_prompt = None;
    }
    fn ai(&mut self, q: String) {
        if self.busy {
            return;
        }
        let n = self.notes[self.selected].clone();
        if n.lines.is_empty() {
            self.status = "还没有可用的发言".into();
            return;
        }
        self.busy = true;
        self.last_ai = Instant::now();
        if q.is_empty() {
            self.asked = n.lines.len()
        }
        let tx = self.tx.clone();
        let c = self.config.clone();
        std::thread::spawn(move || {
            let answer = service::ask(&n, &c, &q).map_err(|e| e.to_string());
            let _ = tx.send(Event::Response(n.id, q, answer));
        });
    }
    fn import(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("录音", &["wav", "mp3", "m4a", "ogg"])
            .pick_file()
        else {
            return;
        };
        self.busy = true;
        self.status = "正在转写录音…".into();
        let tx = self.tx.clone();
        let config = self.config.clone();
        let project = self.project.clone();
        std::thread::spawn(move || {
            let result = service::import(&path, &config, &project)
                .map(|lines| {
                    let mut n = Note::new(
                        path.file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .as_ref(),
                        &project,
                    );
                    n.lines = lines;
                    (n, path)
                })
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::Imported(result));
        });
    }
    fn check_name(&mut self, text: &str) {
        if self.last_alert.elapsed().as_secs() < 12 {
            return;
        }
        if self
            .config
            .names
            .split([',', '，', '、'])
            .map(str::trim)
            .any(|s| !s.is_empty() && text.contains(s))
        {
            self.alert = text.into();
            self.last_alert = Instant::now()
        }
    }
    fn events(&mut self, ctx: &egui::Context) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Voices(key, r) => {
                    self.busy = false;
                    if let Some(n) = self.notes.iter_mut().find(|n| n.id == key) {
                        match r {
                            Ok(names) => {
                                n.names.extend(names);
                                self.dirty = true;
                                self.voices = voice::load().unwrap_or_default();
                            }
                            Err(e) => self.status = e,
                        }
                    }
                    if !self.config.key.is_empty()
                        && self.notes[self.selected].id == key
                        && !self.notes[self.selected].lines.is_empty()
                    {
                        self.ai(String::new())
                    }
                }
                Event::Notice(s) | Event::SavedError(s) => self.status = s,
                Event::Draft(me, text) => {
                    if !me {
                        self.check_name(&text)
                    }
                    self.drafts[me as usize] = text;
                }
                Event::Line(me, line) => {
                    if !me {
                        self.check_name(&line.text)
                    }
                    self.drafts[me as usize].clear();
                    let lines = &mut self.notes[0].lines;
                    let i = lines.partition_point(|l| l.start <= line.start);
                    lines.insert(i, line);
                    self.dirty = true;
                }
                Event::Photo(photo) => {
                    if self.stop.is_some() && !self.stopping {
                        self.notes[0].photos.push(photo);
                        self.dirty = true
                    }
                }
                Event::Stopped => {
                    self.stop = None;
                    self.stopping = false;
                    self.drafts = Default::default();
                    self.notes[0].active = false;
                    self.dirty = true;
                    self.flush();
                    if !self.voices.is_empty() && !self.busy && !self.notes[0].lines.is_empty() {
                        let snapshot = self.notes[0].clone();
                        let send = self.tx.clone();
                        self.busy = true;
                        std::thread::spawn(move || {
                            let names = voice::identify(&snapshot).map_err(|e| e.to_string());
                            let _ = send.send(Event::Voices(snapshot.id, names));
                        });
                    } else if !self.config.key.is_empty() && !self.notes[0].lines.is_empty() {
                        self.ai(String::new())
                    }
                }
                Event::Response(note, q, res) => {
                    self.busy = false;
                    if let Some(i) = self.notes.iter().position(|n| n.id == note) {
                        let n = &mut self.notes[i];
                        match res {
                            Ok(v) if q.is_empty() => {
                                if let Err(e) = service::apply(n, &v) {
                                    self.status = e.to_string()
                                }
                            }
                            Ok(v) => {
                                n.chat.push(q);
                                n.chat.push(v);
                            }
                            Err(e) => self.status = e,
                        }
                        let _ = self.writer.send(n.clone());
                        if i == self.selected {
                            self.dirty = true
                        }
                        if !n.active
                            && self.asked > 0
                            && n.lines.len() > self.asked
                            && i == self.selected
                            && self.stop.is_none()
                        {
                            self.ai(String::new())
                        }
                    }
                }
                Event::Imported(r) => {
                    self.busy = false;
                    match r {
                        Err(e) => self.status = e,
                        Ok((n, path)) => {
                            self.flush();
                            self.status.clear();
                            let dir = folder(&n.id);
                            let _ = std::fs::create_dir_all(&dir);
                            let dest = dir
                                .join("import")
                                .with_extension(path.extension().unwrap_or_default());
                            if std::fs::copy(&path, dest).is_err() {
                                self.status = "未能复制原录音".into()
                            }
                            self.notes.insert(0, n);
                            self.open(0);
                            self.dirty = true;
                            if !self.config.key.is_empty() {
                                self.ai(String::new())
                            }
                        }
                    }
                }
                Event::Windows(list) => {
                    if self.stop.is_none() && self.config.detect {
                        let candidate = list.iter().find(|w| {
                            w.conference()
                                && self
                                    .windows
                                    .iter()
                                    .any(|old| old.handle == w.handle && old.conference())
                        });
                        if let Some(w) = candidate {
                            if self.last_prompt != Some(w.handle) {
                                self.last_prompt = Some(w.handle);
                                self.meeting_prompt = Some(w.clone());
                            }
                        } else if !list.iter().any(|w| Some(w.handle) == self.last_prompt) {
                            self.last_prompt = None;
                            self.meeting_prompt = None
                        }
                    }
                    self.windows = list;
                }
            }
        }
        if self.dirty && self.last_save.elapsed().as_secs() >= 2 {
            self.flush()
        }
        if self.stop.is_some()
            && !self.stopping
            && !self.busy
            && !self.config.key.is_empty()
            && self.last_ai.elapsed().as_secs() >= 60
            && self.notes[0].lines.len() > self.asked
        {
            self.ai(String::new())
        }
        if self.stop.is_none() && self.last_scan.elapsed().as_secs() >= 4 {
            self.last_scan = Instant::now();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Event::Windows(window::windows()));
            });
        }
        if !self.alert.is_empty() && self.last_alert.elapsed().as_millis() < 160 {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ))
        }
        ctx.request_repaint_after(Duration::from_millis(if self.stop.is_some() {
            160
        } else {
            700
        }));
    }
    fn home(&mut self, ui: &mut egui::Ui) {
        ui.heading(
            RichText::new("FishMeeting")
                .size(34.)
                .color(Color32::from_rgb(67, 108, 245)),
        );
        if let Some(w) = self.meeting_prompt.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("检测到 {}", w.title));
                if ui.button("选择该窗口").clicked() {
                    self.window = Some(w);
                    self.meeting_prompt = None
                }
                if ui.button("忽略").clicked() {
                    self.meeting_prompt = None
                }
            });
        }
        egui::Frame::group(ui.style())
            .inner_margin(20.)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading("新会议");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.title).hint_text("会议名称（可选）"),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.project).hint_text("项目名称（可选）"),
                    );
                });
                ui.checkbox(&mut self.mic, "同时录制麦克风");
                ui.horizontal_wrapped(|ui| {
                    ui.label("演示画面");
                    egui::ComboBox::from_id_salt("capture")
                        .selected_text(
                            self.window
                                .as_ref()
                                .map(|w| w.title.clone())
                                .unwrap_or("不截图".into()),
                        )
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(self.window.is_none(), "不截图")
                                .clicked()
                            {
                                self.window = None
                            }
                            for w in &self.windows {
                                if ui
                                    .selectable_label(
                                        self.window.as_ref().map(|s| s.handle) == Some(w.handle),
                                        &w.title,
                                    )
                                    .clicked()
                                {
                                    self.window = Some(w.clone())
                                }
                            }
                        });
                });
                ui.label(if self.config.speech.trim().is_empty() {
                    "仅在本机录音 · 在设置中启用转写"
                } else {
                    "豆包 2.0 · 电脑声音将用于实时转写"
                });
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !self.busy,
                            egui::Button::new(
                                RichText::new("开始记录").size(18.).color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(49, 92, 228)),
                        )
                        .clicked()
                    {
                        self.start()
                    }
                    if ui
                        .add_enabled(!self.busy, egui::Button::new("导入录音"))
                        .clicked()
                    {
                        self.import()
                    }
                });
            });
        ui.heading("会议库");
        ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("搜索会议、项目"));
        let mut choice = None;
        for (i, n) in self.notes.iter().enumerate() {
            if !n.title.contains(&self.query) && !n.project.contains(&self.query) {
                continue;
            }
            ui.horizontal(|ui| {
                if ui.link(RichText::new(&n.title).size(17.)).clicked() {
                    choice = Some(i)
                }
                ui.label(&n.project);
                ui.weak(format!(
                    "{} 段发言 · {} 项待办",
                    n.lines.len(),
                    n.tasks.iter().filter(|t| !t.done).count()
                ));
            });
            ui.separator();
        }
        if let Some(i) = choice {
            self.open(i)
        }
    }
    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("模型与服务");
        let c = &mut self.config;
        for (label, s, secret) in [
            ("豆包语音 API Key", &mut c.speech, true),
            ("模型服务地址", &mut c.base, false),
            ("模型名称", &mut c.model, false),
            ("模型 API Key", &mut c.key, true),
            ("点名提醒 · 名字和昵称", &mut c.names, false),
        ] {
            ui.label(label);
            ui.add(
                egui::TextEdit::singleline(s)
                    .desired_width(550.)
                    .password(secret),
            );
        }
        ui.checkbox(&mut c.images, "向纪要模型发送会议截图");
        ui.checkbox(&mut c.detect, "检测会议窗口并提醒");
        ui.heading("本机声纹库");
        for name in self.voices.keys().cloned().collect::<Vec<_>>() {
            ui.horizontal(|ui| {
                ui.label(&name);
                if ui.button("移除声纹").clicked() {
                    let mut next = self.voices.clone();
                    next.remove(&name);
                    match voice::save(&next) {
                        Ok(()) => self.voices = next,
                        Err(e) => self.status = e.to_string(),
                    }
                }
            });
        }
        ui.heading("识别词典");
        ui.add(egui::TextEdit::singleline(&mut self.project).hint_text("项目，留空为通用词典"));
        ui.add(
            egui::TextEdit::multiline(c.words.entry(self.project.trim().into()).or_default())
                .hint_text("每行一个词"),
        );
        if ui.button("保存设置").clicked() {
            self.status = match write(&root().join("settings.json"), c) {
                Ok(()) => "设置已保存".into(),
                Err(e) => e.to_string(),
            }
        }
    }
    fn play(&mut self, t: f64, me: bool) -> anyhow::Result<()> {
        use rodio::Source;
        self.player = None;
        let dir = folder(&self.notes[self.selected].id);
        let path = if me {
            dir.join("mic.wav")
        } else {
            dir.join("system.wav")
        };
        let path = if path.exists() {
            path
        } else {
            std::fs::read_dir(&dir)?
                .flatten()
                .map(|f| f.path())
                .find(|p| p.file_stem() == Some(std::ffi::OsStr::new("import")))
                .ok_or_else(|| anyhow::anyhow!("找不到录音"))?
        };
        let (stream, handle) = rodio::OutputStream::try_default()?;
        let sink = rodio::Sink::try_new(&handle)?;
        let file = std::io::BufReader::new(std::fs::File::open(path)?);
        sink.append(rodio::Decoder::new(file)?.skip_duration(Duration::from_secs_f64(t.max(0.))));
        self.player = Some((stream, sink));
        Ok(())
    }
    fn meeting(&mut self, ui: &mut egui::Ui) {
        let i = self.selected;
        ui.horizontal_wrapped(|ui| {
            ui.heading(&self.notes[i].title);
            ui.weak(&self.notes[i].project);
            if let Some(stop) = &self.stop {
                ui.label(
                    RichText::new(stamp(now() - self.notes[i].started)).color(Color32::LIGHT_RED),
                );
                if ui
                    .add_enabled(
                        !self.stopping,
                        egui::Button::new(if self.stopping {
                            "保存中…"
                        } else {
                            "结束记录"
                        }),
                    )
                    .clicked()
                {
                    stop.store(true, Ordering::Release);
                    self.stopping = true
                }
            } else {
                if ui.button("播放").clicked() {
                    if let Err(e) = self.play(0., false) {
                        self.status = e.to_string()
                    }
                }
                if self.player.is_some() && ui.button("停止播放").clicked() {
                    self.player = None
                }
            }
            if ui
                .add_enabled(!self.busy, egui::Button::new("生成纪要"))
                .clicked()
            {
                self.ai(String::new())
            }
            if self.busy {
                ui.spinner();
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (index, name) in ["会议纪要", "完整转写", "问助手", "连接 iPhone", "截图"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.tab, index, *name);
            }
        });
        ui.separator();
        let mut play = None;
        match self.tab {
            0 => {
                let n = &mut self.notes[i];
                if n.points.is_empty() {
                    ui.label("还没有纪要。配置模型后可根据转写整理。");
                }
                for p in &n.points {
                    ui.label(RichText::new(&p.text).size(17.));
                    if let Some(photo) = n.photos.iter().find(|im| Some(&im.id) == p.photo.as_ref())
                    {
                        draw_photo(ui, photo, &mut self.images);
                        if let Some(caption) = &p.caption {
                            ui.weak(caption);
                        }
                    }
                    if let Some(tail) = &p.after {
                        ui.label(tail);
                    }
                    ui.add_space(8.);
                }
                if !n.tasks.is_empty() {
                    ui.heading("行动项");
                }
                for task in &mut n.tasks {
                    if ui.checkbox(&mut task.done, &task.text).changed() {
                        self.dirty = true;
                    }
                }
            }
            1 => {
                let n = &mut self.notes[i];
                for draft in &self.drafts {
                    if !draft.is_empty() {
                        ui.weak(draft);
                    }
                }
                if let Some((k, v, line)) = &mut self.rename {
                    let mut done = false;
                    ui.horizontal(|ui| {
                        ui.label(&*k);
                        ui.text_edit_singleline(v);
                        if ui.button("应用到本场会议").clicked() && !v.trim().is_empty() {
                            n.names.insert(k.clone(), v.trim().into());
                            self.dirty = true;
                            done = true
                        }
                        if !n.active
                            && can_register(n, line)
                            && ui.button("已获同意，登记声纹").clicked()
                        {
                            let name = v.trim().to_owned();
                            let sample = line.clone();
                            let key = n.id.clone();
                            let send = self.tx.clone();
                            self.busy = true;
                            std::thread::spawn(move || {
                                let result = voice::enroll(&key, &sample, &name)
                                    .map(|_| {
                                        std::collections::BTreeMap::from([(sample.speaker, name)])
                                    })
                                    .map_err(|e| e.to_string());
                                let _ = send.send(Event::Voices(key, result));
                            });
                            done = true;
                        }
                        if ui.button("取消").clicked() {
                            done = true
                        }
                    });
                    if done {
                        self.rename = None
                    }
                }
                for l in n.lines.iter().rev() {
                    ui.horizontal(|ui| {
                        if ui.link(n.speaker(&l.speaker)).clicked() {
                            self.rename = Some((
                                l.speaker.clone(),
                                n.speaker(&l.speaker).to_owned(),
                                l.clone(),
                            ))
                        }
                        if ui
                            .add_enabled(!n.active, egui::Button::new(stamp(l.start)))
                            .clicked()
                        {
                            play = Some((l.start, l.speaker == "我"))
                        }
                        ui.label(&l.text);
                    });
                }
            }
            2 => {
                ui.horizontal(|ui| {
                    let enter = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.question)
                                .hint_text("刚才说了什么？")
                                .desired_width(370.),
                        )
                        .lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui
                        .add_enabled(!self.busy, egui::Button::new("发送"))
                        .clicked()
                        || enter)
                        && !self.question.trim().is_empty()
                        && !self.busy
                    {
                        let q = std::mem::take(&mut self.question);
                        self.ai(q)
                    }
                });
                for pair in self.notes[i].chat.chunks(2).rev() {
                    ui.strong(&pair[0]);
                    if let Some(answer) = pair.get(1) {
                        ui.label(answer);
                        ui.separator();
                    }
                }
            }
            3 => {
                if let Some(share) = &self.share {
                    ui.label("在同一局域网内，用 FishMeeting 扫码同步当前会议。");
                    if let Some(tex) = &self.qr {
                        ui.image((tex.id(), Vec2::splat(260.)));
                    }
                    if ui.button("复制连接码").clicked() {
                        ui.ctx().copy_text(share.code.clone())
                    }
                    if ui.button("停止共享").clicked() {
                        self.share = None;
                        self.qr = None
                    }
                } else {
                    ui.checkbox(&mut self.with_audio, "会后允许下载系统录音");
                    if ui.button("开始共享本场会议").clicked() {
                        match link::Share::start(&self.notes[i], self.with_audio) {
                            Ok(share) => {
                                if let Ok(q) = qrcode::QrCode::new(share.code.as_bytes()) {
                                    let img = q
                                        .render::<image::Luma<u8>>()
                                        .min_dimensions(320, 320)
                                        .build();
                                    self.qr = Some(ui.ctx().load_texture(
                                        "pair",
                                        egui::ColorImage::from_gray(
                                            [img.width() as usize, img.height() as usize],
                                            img.as_raw(),
                                        ),
                                        egui::TextureOptions::NEAREST,
                                    ));
                                }
                                self.share = Some(share)
                            }
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                }
            }
            _ => {
                for p in self.notes[i].photos.iter().rev() {
                    draw_photo(ui, p, &mut self.images)
                }
            }
        }
        if let Some((start, me)) = play {
            if let Err(e) = self.play(start, me) {
                self.status = e.to_string()
            }
        }
    }
}
fn can_register(n: &Note, l: &Line) -> bool {
    l.end - l.start >= 2. && l.speaker != "我" && folder(&n.id).join("system.wav").exists()
}
fn draw_photo(ui: &mut egui::Ui, p: &Photo, images: &mut HashMap<String, TextureHandle>) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().min(430.), 245.),
        egui::Sense::hover(),
    );
    if !ui.is_rect_visible(rect) {
        return;
    }
    if !images.contains_key(&p.id) {
        if let Some(img) = STANDARD
            .decode(&p.jpeg)
            .ok()
            .and_then(|b| image::load_from_memory(&b).ok())
        {
            let rgb = img.thumbnail(860, 490).to_rgb8();
            if images.len() >= 12 {
                images.clear();
            }
            images.insert(
                p.id.clone(),
                ui.ctx().load_texture(
                    p.id.clone(),
                    egui::ColorImage::from_rgb(
                        [rgb.width() as usize, rgb.height() as usize],
                        rgb.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                ),
            );
        }
    }
    if let Some(tex) = images.get(&p.id) {
        let size = tex.size_vec2();
        let scale = (rect.width() / size.x).min(rect.height() / size.y);
        ui.painter().image(
            tex.id(),
            egui::Rect::from_min_size(rect.min, size * scale),
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            Color32::WHITE,
        );
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.events(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && self.stop.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.status = "请先结束录音，再退出应用".into()
        }
        egui::SidePanel::left("navigation")
            .exact_width(145.)
            .show(ctx, |ui| {
                ui.add_space(24.);
                ui.heading("FishMeeting");
                ui.small(concat!("Windows · ", env!("CARGO_PKG_VERSION")));
                ui.add_space(20.);
                for (page, label) in [
                    (Page::Home, "会议库"),
                    (Page::Tasks, "行动项"),
                    (Page::Settings, "模型与服务"),
                ] {
                    if ui
                        .add_enabled(
                            self.stop.is_none(),
                            egui::SelectableLabel::new(self.page == page, label),
                        )
                        .clicked()
                    {
                        self.flush();
                        self.share = None;
                        self.qr = None;
                        self.player = None;
                        self.page = page;
                        self.status.clear();
                    }
                }
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(16.);
            if !self.alert.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        Color32::from_rgb(225, 130, 48),
                        format!("有人叫你 · {}", self.alert),
                    );
                    if ui.button("帮我回答").clicked() {
                        self.tab = 2;
                        self.ai("刚刚有人叫我吗？结合上下文给出简短的回答建议。".into());
                        self.alert.clear();
                    }
                    if ui.button("知道了").clicked() {
                        self.alert.clear()
                    }
                });
            }
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
            egui::ScrollArea::vertical()
                .id_salt((self.page as usize, self.tab, self.selected))
                .show(ui, |ui| match self.page {
                    Page::Home => self.home(ui),
                    Page::Settings => self.settings(ui),
                    Page::Meeting => self.meeting(ui),
                    Page::Tasks => {
                        ui.heading("行动项");
                        for n in &mut self.notes {
                            if !n.tasks.is_empty() {
                                ui.strong(&n.title);
                                let mut changed = false;
                                for item in &mut n.tasks {
                                    changed |= ui.checkbox(&mut item.done, &item.text).changed()
                                }
                                if changed {
                                    let _ = self.writer.send(n.clone());
                                }
                            }
                        }
                    }
                });
        });
    }
}
impl Drop for App {
    fn drop(&mut self) {
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Release)
        }
        self.flush();
        let (disconnected, _) = channel();
        self.writer = disconnected;
        if let Some(worker) = self.saver.take() {
            let _ = worker.join();
        }
    }
}
