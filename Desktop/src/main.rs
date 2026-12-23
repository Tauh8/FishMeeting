#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod desktop;
mod platform;
mod providers;
use platform::screen;
#[cfg(target_os = "macos")]
#[path = "platform/macos/tap.rs"]
mod tap;
mod updates;
const NAME: &str = "FishMeeting";
mod audio;
mod detection;
mod echo;
mod invite;
mod library;
mod link;
mod minutes;
mod model;
mod recording;
mod reminders;
mod retrieval;
mod service;
mod session;
mod shared;
mod speech;
mod vocabulary;
mod voice;
mod window;
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui::{self, Color32, RichText, TextureHandle, Vec2};
use model::*;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

enum Event {
    Level(f32),
    LiveVoice(String, String),
    Enrolled(String, Result<(String, String), String>),
    Voices(
        String,
        Result<std::collections::BTreeMap<String, String>, String>,
    ),
    Notice(String),
    Draft(bool, String),
    Line(bool, Line),
    Photo(String, Photo),
    Stopped,
    Minutes(Box<minutes::Response>),
    Transcribed(String, Result<Vec<Line>, String>),
    Imported(Result<Box<Note>, String>),
    Windows(Vec<window::Window>, detection::Snapshot),
    SavedError(String),
}
#[derive(PartialEq, Copy, Clone)]
enum Page {
    Home,
    Meeting,
    Settings,
    Tasks,
    Library,
    Dictionary,
}
struct App {
    library_loading: Option<Receiver<library::Loaded>>,
    updater: platform::updates::Updater,
    notes: Vec<Note>,
    selected: usize,
    config: Config,
    invitation: invite::Invitation,
    preferences: shared::Preferences,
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
    minutes: minutes::State,
    busy: bool,
    question: String,
    tab: usize,
    windows: Vec<window::Window>,
    window: Option<window::Window>,
    last_scan: Instant,
    detector: detection::Detector,
    scanning: bool,
    meeting_prompt: Option<window::Window>,
    alert: String,
    last_alert: Instant,
    share: Option<link::Share>,
    with_audio: bool,
    qr: Option<TextureHandle>,
    images: HashMap<String, TextureHandle>,
    reader: speech::Reader,
    player: Option<audio::Playback>,
    rename: Option<(String, String, Line)>,
    voices: voice::Voices,
    level: f32,
    ui_state: desktop::State,
    watches: reminders::Reminders,
    clock: session::Clock,
}
fn main() -> eframe::Result<()> {
    if let Some(op) = std::env::args_os()
        .nth(1)
        .filter(|s| s == "--create-invitation" || s == "--verify-invitation")
    {
        let Some(dir) = std::env::args_os().nth(2) else {
            eprintln!("请指定本地邀请目录");
            std::process::exit(26)
        };
        if let Err(e) = invite::prepare(std::path::Path::new(&dir), op == "--verify-invitation") {
            eprintln!("邀请配置不可用。{e}");
            std::process::exit(26);
        }
        println!("邀请配置验证通过");
        return Ok(());
    }

    if std::env::args_os()
        .nth(1)
        .is_some_and(|v| v == "--prepare-shared-settings")
    {
        if let Err(e) = shared::Preferences::verify() {
            eprintln!("无法读取共享设置。{e}");
            std::process::exit(25)
        }
        return Ok(());
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|v| v == "--verify-desktop-release")
    {
        let result = updates::latest();
        if let Ok(tag) = result {
            println!("Verified desktop release {tag}");
            return Ok(());
        }
        std::process::exit(25)
    }
    #[cfg(target_os = "macos")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|v| v == "--check-update")
    {
        if let Err(e) = platform::updates::verify_feed() {
            eprintln!("{e}");
            std::process::exit(24)
        }
        return Ok(());
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--self-test")) {
        #[cfg(target_os = "macos")]
        if std::env::current_exe().is_ok_and(|p| p.ends_with("Contents/MacOS/fishmeeting-rust"))
            && platform::updates::framework().is_err()
        {
            std::process::exit(23)
        }
        // Exercise the packaged EXE, model, and home layout without capturing user audio.
        if voice::self_test().is_err() {
            std::process::exit(21);
        }
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx);
        if !app.smoke_layout(&ctx) {
            std::process::exit(22)
        }
        return Ok(());
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!(
        "../../Support/Brand/FishMeeting-Icon.png"
    ))
    .ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1240., 800.])
        .with_min_inner_size([820., 600.]);
    #[cfg(target_os = "macos")]
    {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_title_shown(false)
            .with_titlebar_shown(false);
    }
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon)
    }
    eframe::run_native(
        NAME,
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

        desktop::install_fonts(&mut fonts);
        ctx.set_fonts(fonts);
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(12., 12.);
        style.spacing.button_padding = Vec2::new(14., 8.);

        desktop::setup(ctx, &mut style);
        ctx.set_style(style);

        let (preferences, config, initial_status) = shared::Preferences::open();
        let (tx, rx) = channel();
        let mut config = config;
        let invitation = invite::Invitation::open(&mut config);
        let (writer, incoming) = channel::<Note>();
        let msg = tx.clone();
        let saver = std::thread::spawn(move || {
            while let Ok(first) = incoming.recv() {
                // A busy disk can leave several snapshots queued for a single recording.
                // Commit its latest state, still draining every meeting at shutdown.
                let mut latest = std::collections::BTreeMap::new();
                for note in std::iter::once(first).chain(incoming.try_iter().take(63)) {
                    latest.insert(note.id.clone(), note);
                }
                for note in latest.into_values() {
                    if let Err(e) = note.save() {
                        let _ = msg.send(Event::SavedError(e.to_string()));
                    }
                }
            }
        });
        let then = Instant::now() - Duration::from_secs(30);
        Self {
            config,
            invitation,
            notes: vec![],
            library_loading: library::begin(ctx.clone()),
            updater: Default::default(),
            selected: 0,
            page: Page::Home,
            title: String::new(),
            project: String::new(),
            query: String::new(),
            mic: false,
            stop: None,
            stopping: false,
            preferences,
            status: initial_status,
            drafts: Default::default(),
            tx,
            rx,
            writer,
            saver: Some(saver),
            dirty: false,
            last_save: then,
            minutes: Default::default(),
            busy: false,
            question: String::new(),
            tab: 0,
            windows: vec![],
            window: None,
            last_scan: then,
            detector: Default::default(),
            scanning: false,
            meeting_prompt: None,
            alert: String::new(),
            last_alert: then,
            share: None,
            with_audio: false,
            qr: None,
            images: HashMap::new(),
            reader: Default::default(),
            player: None,
            rename: None,
            voices: if std::env::args_os()
                .nth(1)
                .is_some_and(|a| a == "--self-test")
            {
                Default::default()
            } else {
                voice::load().unwrap_or_default()
            },
            level: 0.,
            ui_state: desktop::State::default(),
            watches: Default::default(),
            clock: Default::default(),
        }
    }
    fn smoke_layout(&mut self, ctx: &egui::Context) -> bool {
        if self.mic || !self.notes.is_empty() {
            return false;
        }
        self.notes.push(Note::new("课程记录", "课程"));
        let mut valid = true;
        for page in [
            Page::Home,
            Page::Library,
            Page::Tasks,
            Page::Dictionary,
            Page::Settings,
            Page::Meeting,
        ] {
            self.page = page;
            for (w, h) in [(820., 600.), (1240., 800.)] {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, h),
                    )),
                    ..Default::default()
                };
                let output = ctx.run(input, |ctx| self.desktop(ctx));
                valid &= !output.shapes.is_empty();
            }
        }
        self.dirty = false;
        self.notes.clear();
        valid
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
        self.reader.stop();
        self.flush();
        self.share = None;
        self.qr = None;
        self.with_audio = false;
        self.rename = None;
        self.images.clear();
        self.player = None;

        {
            self.ui_state.assistant = false;
            self.ui_state.previous = self.page;
            self.ui_state.chat = Default::default();
        }
        self.selected = index;
        self.page = Page::Meeting;
        self.tab = 0;
        self.alert.clear();
        self.question.clear();
    }
    fn start(&mut self) {
        self.reader.stop();
        self.flush();

        if let Some(w) = &self.window {
            if !self
                .windows
                .iter()
                .any(|a| a.pid == w.pid && a.handle == w.handle)
            {
                self.status = "关联的窗口已关闭，请重新选择或关闭截图".into();
                self.window = None;
                return;
            }
        }
        let mut n = Note::new(&self.title, &self.project);
        n.active = true;
        if let Err(e) = n.save() {
            self.status = e.to_string();
            return;
        }

        {
            self.clock = Default::default();
            self.level = -1.;
            self.watches = Default::default();
            self.last_alert = Instant::now() - Duration::from_secs(30);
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
            self.clock.clone(),
        );
        if let Some(w) = self.window.take() {
            window::watch(
                w,
                n.id.clone(),
                flag.clone(),
                self.tx.clone(),
                self.clock.clone(),
            );
        }
        self.notes.insert(0, n);
        self.open(0);
        self.tab = 1;

        {
            self.ui_state.assistant = true;
        }
        self.stop = Some(flag);
        self.stopping = false;
        self.mic = false;

        {
            self.minutes = Default::default();
        }
        self.meeting_prompt = None;
    }
    fn import(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "录音",
                &[
                    "wav", "mp3", "m4a", "ogg", "mp4", "mov", "m4v", "flac", "aiff", "aac", "caf",
                ],
            )
            .pick_file()
        else {
            return;
        };
        self.import_file(path);
    }
    fn import_file(&mut self, path: std::path::PathBuf) {
        self.busy = true;
        self.status = "正在转写录音…".into();
        let tx = self.tx.clone();
        let config = self.config.clone();
        let project = self.project.clone();

        let config = config.file_config();
        std::thread::spawn(move || {
            let result = service::import_note(&path, &config, &project)
                .map(|mut n| {
                    n.placeholder = Some(true);
                    Box::new(n)
                })
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::Imported(result));
        });
    }
    fn check_name(&mut self, text: &str, finalized: bool) {
        if self.config.alerts_off || self.clock.is_paused() || self.stopping {
            return;
        }
        if self.last_alert.elapsed().as_secs() < 12 {
            return;
        }

        let matched = reminders::matches_name(text, &self.config.names, finalized);
        if matched {
            self.alert = text.into();
            self.last_alert = Instant::now()
        }
    }
    fn finish_document(&mut self) {
        if !self.voices.is_empty() && !self.busy && !self.notes[0].lines.is_empty() {
            let snapshot = self.notes[0].clone();
            let send = self.tx.clone();
            self.busy = true;
            std::thread::spawn(move || {
                let names = voice::identify(&snapshot).map_err(|e| e.to_string());
                let _ = send.send(Event::Voices(snapshot.id, names));
            });
        } else if !self.config.key.is_empty() && !self.notes[0].lines.is_empty() {
            self.run_minutes(minutes::Lane::Final, false, 0);
        }
    }
    fn events(&mut self, ctx: &egui::Context) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Enrolled(key, result) => {
                    self.busy = false;
                    match result {
                        Ok((label, name)) => {
                            if let Some(n) = self.notes.iter_mut().find(|n| n.id == key) {
                                n.names.insert(label, name);
                                let _ = self.writer.send(n.clone());
                            }
                            self.voices = voice::load().unwrap_or_default();
                        }
                        Err(e) => self.status = e,
                    }
                }
                Event::Voices(key, r) => {
                    self.busy = false;
                    if let Some(n) = self.notes.iter_mut().find(|n| n.id == key) {
                        match r {
                            Ok(names) => {
                                for (label, name) in names {
                                    n.names.entry(label).or_insert(name);
                                }
                                let _ = self.writer.send(n.clone());
                                self.dirty = true;
                                self.voices = voice::load().unwrap_or_default();
                            }
                            Err(e) => self.status = e,
                        }
                    }

                    if !self.config.key.is_empty() {
                        if let Some(i) = self.notes.iter().position(|n| n.id == key && !n.active) {
                            self.run_minutes(minutes::Lane::Final, false, i);
                        }
                    }
                }

                Event::Level(v) => self.level = v,
                Event::LiveVoice(label, name) => {
                    if let Some(n) = self.notes.first_mut().filter(|n| n.active) {
                        n.names.entry(label).or_insert(name);
                        self.dirty = true;
                    }
                }
                Event::Notice(s) | Event::SavedError(s) => self.status = s,
                Event::Draft(me, text) => {
                    if self.clock.is_paused() {
                        continue;
                    }
                    if !me {
                        self.check_name(&text, false)
                    }
                    self.drafts[me as usize] = text;
                }
                Event::Line(me, line) => {
                    if !me {
                        self.check_name(&line.text, true);

                        if !self.stopping && !self.clock.is_paused() {
                            self.watches.receive(&line, &self.config.names);
                        }
                    }
                    self.drafts[me as usize].clear();
                    let lines = &mut self.notes[0].lines;
                    let i = lines.partition_point(|l| l.start <= line.start);
                    lines.insert(i, line);
                    self.dirty = true;
                }
                Event::Photo(key, photo) => {
                    if self.clock.is_paused() {
                        continue;
                    }
                    if self.stop.is_some() && !self.stopping && self.notes[0].id == key {
                        self.notes[0].photos.push(photo);
                        self.dirty = true
                    }
                }
                Event::Stopped => {
                    {
                        self.watches = Default::default();
                        self.alert.clear();
                        self.minutes.invalidate();
                    }
                    self.stop = None;
                    self.stopping = false;
                    self.drafts = Default::default();
                    self.notes[0].active = false;

                    if self.notes[0].lines.is_empty()
                        && self.notes[0].photos.is_empty()
                        && !self.status.is_empty()
                    {
                        let dir = folder(&self.notes[0].id);
                        if !["system.wav", "mic.wav"]
                            .iter()
                            .any(|file| dir.join(file).metadata().is_ok_and(|m| m.len() > 44))
                        {
                            self.dirty = false;
                            let empty = self.notes.remove(0);
                            self.title = empty.title;
                            self.page = Page::Home;
                            self.share = None;
                            self.qr = None;
                            self.tab = 0;
                            let _ = std::fs::remove_file(dir.join("rust-state.json"));
                            let _ = std::fs::remove_file(dir.join("meeting.json"));
                            let _ = std::fs::remove_dir(&dir);
                            continue;
                        }
                    }
                    self.dirty = true;
                    self.flush();
                    self.finish_document();
                }

                Event::Minutes(reply) => self.receive_minutes(*reply),
                Event::Transcribed(id, result) => self.transcribed(&id, result),
                Event::Imported(r) => {
                    self.busy = false;
                    match r {
                        Err(e) => self.status = e,
                        Ok(n) => {
                            self.flush();
                            self.status.clear();

                            self.notes.insert(0, *n);
                            self.open(0);
                            self.dirty = true;

                            self.finish_document();
                        }
                    }
                }

                Event::Windows(list, sample) => {
                    self.scanning = false;
                    if self.detector.update(
                        sample,
                        self.config.detect,
                        self.stop.is_some(),
                        &mut self.meeting_prompt,
                    ) && !self.stopping
                    {
                        self.status = "检测到会议已结束，是否结束记录？".into();
                    }
                    self.windows = list;
                }
            }
        }
        if self.dirty && self.last_save.elapsed().as_secs() >= 2 {
            self.flush()
        }

        self.tick_minutes();

        if !self.scanning
            && (self.config.detect
                || matches!(self.ui_state.dialog, Some(desktop::Dialog::Window))
                || self.window.is_some())
            && self.last_scan.elapsed().as_secs() >= 2
        {
            self.last_scan = Instant::now();
            self.scanning = true;
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let list = window::windows();
                let sample = detection::snapshot(&list);
                let _ = tx.send(Event::Windows(list, sample));
            });
        }

        if self.watches.hits.len() > self.ui_state.last_hits {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Critical,
            ));
        }

        {
            self.ui_state.last_hits = self.watches.hits.len();
        }
        if !self.alert.is_empty()
            && self.last_alert.elapsed().as_millis() < 160
            && self.config.strong_alert
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Critical,
            ));
        }
        ctx.request_repaint_after(Duration::from_millis(if self.stop.is_some() {
            160
        } else {
            700
        }));
    }

    fn play(&mut self, t: f64, me: bool, duration: Option<f64>) -> anyhow::Result<()> {
        self.reader.stop();
        self.player = None;
        self.player = Some(audio::Playback::start(
            folder(&self.notes[self.selected].id),
            t,
            me,
            duration,
            self.tx.clone(),
        )?);
        Ok(())
    }
    fn phone(&mut self, ui: &mut egui::Ui) {
        let i = self.selected;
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
            desktop::checkbox(
                ui,
                &mut self.with_audio,
                RichText::new("会后允许下载系统录音").color(desktop::INK),
            );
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
}
fn can_register(n: &Note, l: &Line) -> bool {
    let track = library::track(&folder(&n.id), false);
    l.end - l.start >= 2. && l.speaker != "我" && track.is_file()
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
            .decode(p.jpeg.as_bytes())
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
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(rx) = &self.library_loading {
            match rx.try_recv() {
                Ok(loaded) => {
                    self.notes = loaded.notes;
                    if !loaded.notice.is_empty() {
                        self.status = loaded.notice;
                    }
                    self.library_loading = None;
                    self.offer_setup();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.centered_and_justified(|ui| {
                            ui.spinner();
                        });
                    });
                    ctx.request_repaint_after(Duration::from_millis(150));
                    return;
                }
                Err(_) => {
                    self.status = "会议库读取中断，请重新打开应用".into();
                    self.library_loading = None;
                }
            }
        }
        self.events(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && self.stop.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.status = "请先结束录音，再退出应用".into()
        }

        {
            let busy = self.stop.is_some() || self.stopping || self.busy;
            self.updater.tick(busy);
            self.desktop(ctx);
            self.updater
                .show(ctx, self.stop.is_some() || self.stopping || self.busy);
        }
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

#[cfg(test)]
mod e2e;
