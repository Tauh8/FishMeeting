#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/desktop.rs"]
mod desktop;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/providers.rs"]
mod providers;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/screen.rs"]
mod screen;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/tap.rs"]
mod tap;
const NAME: &str = "FishMeeting";
mod audio;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/detection.rs"]
mod detection;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/echo.rs"]
mod echo;
mod invite;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/library.rs"]
mod library;
mod link;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/minutes.rs"]
mod minutes;
mod model;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/recording.rs"]
mod recording;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/reminders.rs"]
mod reminders;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/retrieval.rs"]
mod retrieval;
mod service;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/session.rs"]
mod session;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/shared.rs"]
mod shared;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/speech.rs"]
mod speech;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/updates.rs"]
mod updates;
#[cfg(target_os = "macos")]
#[path = "../../MacRust/src/vocabulary.rs"]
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
    #[cfg(target_os = "macos")]
    Level(f32),
    #[cfg(target_os = "macos")]
    LiveVoice(String, String),
    #[cfg(target_os = "macos")]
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
    #[cfg(windows)]
    Response(String, String, Result<String, String>),
    #[cfg(target_os = "macos")]
    Minutes(Box<minutes::Response>),
    #[cfg(target_os = "macos")]
    Transcribed(String, Result<Vec<Line>, String>),
    Imported(Result<(Box<Note>, bool), String>),
    Windows(
        Vec<window::Window>,
        #[cfg(target_os = "macos")] detection::Snapshot,
    ),
    SavedError(String),
}
#[derive(PartialEq, Copy, Clone)]
enum Page {
    Home,
    Meeting,
    Settings,
    Tasks,
    #[cfg(target_os = "macos")]
    Library,
    #[cfg(target_os = "macos")]
    Dictionary,
}
struct App {
    #[cfg(target_os = "macos")]
    library_loading: Option<Receiver<library::Loaded>>,
    #[cfg(target_os = "macos")]
    updater: updates::Updater,
    notes: Vec<Note>,
    selected: usize,
    config: Config,
    invitation: invite::Invitation,
    #[cfg(target_os = "macos")]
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
    #[cfg(target_os = "macos")]
    minutes: minutes::State,
    #[cfg(windows)]
    last_ai: Instant,
    busy: bool,
    #[cfg(windows)]
    asked: usize,
    question: String,
    tab: usize,
    windows: Vec<window::Window>,
    window: Option<window::Window>,
    last_scan: Instant,
    #[cfg(windows)]
    last_prompt: Option<isize>,
    #[cfg(target_os = "macos")]
    detector: detection::Detector,
    #[cfg(target_os = "macos")]
    scanning: bool,
    meeting_prompt: Option<window::Window>,
    alert: String,
    last_alert: Instant,
    share: Option<link::Share>,
    with_audio: bool,
    qr: Option<TextureHandle>,
    images: HashMap<String, TextureHandle>,
    #[cfg(target_os = "macos")]
    reader: speech::Reader,
    #[cfg(target_os = "macos")]
    player: Option<audio::Playback>,
    #[cfg(windows)]
    player: Option<(rodio::OutputStream, rodio::Sink)>,
    rename: Option<(String, String, Line)>,
    voices: voice::Voices,
    #[cfg(target_os = "macos")]
    level: f32,
    #[cfg(target_os = "macos")]
    mac: desktop::State,
    #[cfg(target_os = "macos")]
    watches: reminders::Reminders,
    #[cfg(target_os = "macos")]
    clock: session::Clock,
}
fn main() -> eframe::Result<()> {
    #[cfg(target_os = "macos")]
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
    #[cfg(target_os = "macos")]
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
    #[cfg(target_os = "macos")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|v| v == "--check-update")
    {
        if let Err(e) = updates::verify_feed() {
            eprintln!("{e}");
            std::process::exit(24)
        }
        return Ok(());
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--self-test")) {
        #[cfg(target_os = "macos")]
        if std::env::current_exe().is_ok_and(|p| p.ends_with("Contents/MacOS/fishmeeting-rust"))
            && updates::framework().is_err()
        {
            std::process::exit(23)
        }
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
    #[cfg(target_os = "macos")]
    {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_title_shown(false)
            .with_titlebar_shown(false)
            .with_inner_size([1240., 800.]);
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
        #[cfg(windows)]
        if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\msyh.ttc") {
            fonts
                .font_data
                .insert("yahei".into(), egui::FontData::from_owned(data).into());
            for f in fonts.families.values_mut() {
                f.insert(0, "yahei".into());
            }
        }
        #[cfg(target_os = "macos")]
        desktop::install_fonts(&mut fonts);
        ctx.set_fonts(fonts);
        #[cfg(windows)]
        ctx.set_pixels_per_point(ctx.pixels_per_point().max(1.15));
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(12., 12.);
        style.spacing.button_padding = Vec2::new(14., 8.);
        style.visuals.selection.bg_fill = Color32::from_rgb(60, 91, 225);
        #[cfg(target_os = "macos")]
        desktop::setup(ctx, &mut style);
        ctx.set_style(style);
        #[cfg(target_os = "macos")]
        let (preferences, config, initial_status) = shared::Preferences::open();
        #[cfg(windows)]
        let config = std::fs::read(root().join("settings.json"))
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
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
            #[cfg(windows)]
            notes: Note::load_all(),
            #[cfg(target_os = "macos")]
            notes: vec![],
            #[cfg(target_os = "macos")]
            library_loading: library::begin(ctx.clone()),
            #[cfg(target_os = "macos")]
            updater: Default::default(),
            selected: 0,
            page: Page::Home,
            title: String::new(),
            project: String::new(),
            query: String::new(),
            mic: false,
            stop: None,
            stopping: false,
            #[cfg(windows)]
            status: String::new(),
            #[cfg(target_os = "macos")]
            preferences,
            #[cfg(target_os = "macos")]
            status: initial_status,
            drafts: Default::default(),
            tx,
            rx,
            writer,
            saver: Some(saver),
            dirty: false,
            last_save: then,
            #[cfg(target_os = "macos")]
            minutes: Default::default(),
            #[cfg(windows)]
            last_ai: Instant::now(),
            busy: false,
            #[cfg(windows)]
            asked: 0,
            question: String::new(),
            tab: 0,
            windows: vec![],
            window: None,
            last_scan: then,
            #[cfg(windows)]
            last_prompt: None,
            #[cfg(target_os = "macos")]
            detector: Default::default(),
            #[cfg(target_os = "macos")]
            scanning: false,
            meeting_prompt: None,
            alert: String::new(),
            last_alert: then,
            share: None,
            with_audio: false,
            qr: None,
            images: HashMap::new(),
            #[cfg(target_os = "macos")]
            reader: Default::default(),
            player: None,
            rename: None,
            voices: voice::load().unwrap_or_default(),
            #[cfg(target_os = "macos")]
            level: 0.,
            #[cfg(target_os = "macos")]
            mac: desktop::State::default(),
            #[cfg(target_os = "macos")]
            watches: Default::default(),
            #[cfg(target_os = "macos")]
            clock: Default::default(),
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
        #[cfg(target_os = "macos")]
        self.reader.stop();
        self.flush();
        self.share = None;
        self.qr = None;
        self.with_audio = false;
        self.rename = None;
        self.images.clear();
        self.player = None;
        #[cfg(target_os = "macos")]
        {
            self.mac.assistant = false;
            self.mac.previous = self.page;
            self.mac.chat = Default::default();
        }
        self.selected = index;
        self.page = Page::Meeting;
        self.tab = 0;
        #[cfg(windows)]
        {
            self.asked = 0;
        }
        self.alert.clear();
        self.question.clear();
    }
    fn start(&mut self) {
        #[cfg(target_os = "macos")]
        self.reader.stop();
        self.flush();
        #[cfg(target_os = "macos")]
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
        #[cfg(target_os = "macos")]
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
            #[cfg(target_os = "macos")]
            self.clock.paused.clone(),
        );
        if let Some(w) = self.window.take() {
            window::watch(
                w,
                n.id.clone(),
                flag.clone(),
                self.tx.clone(),
                #[cfg(target_os = "macos")]
                self.clock.clone(),
            );
        }
        self.notes.insert(0, n);
        self.open(0);
        self.tab = 1;
        #[cfg(target_os = "macos")]
        {
            self.mac.assistant = true;
        }
        self.stop = Some(flag);
        self.stopping = false;
        self.mic = false;
        #[cfg(target_os = "macos")]
        {
            self.minutes = Default::default();
        }
        #[cfg(windows)]
        {
            self.last_ai = Instant::now();
            self.asked = 0;
        }
        self.meeting_prompt = None;
    }
    #[cfg(windows)]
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
            .add_filter(
                "录音",
                &[
                    "wav",
                    "mp3",
                    "m4a",
                    "ogg",
                    #[cfg(target_os = "macos")]
                    "mp4",
                    #[cfg(target_os = "macos")]
                    "mov",
                    #[cfg(target_os = "macos")]
                    "m4v",
                    #[cfg(target_os = "macos")]
                    "flac",
                    #[cfg(target_os = "macos")]
                    "aiff",
                    #[cfg(target_os = "macos")]
                    "aac",
                    #[cfg(target_os = "macos")]
                    "caf",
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
        #[cfg(target_os = "macos")]
        let config = config.file_config();
        std::thread::spawn(move || {
            #[cfg(target_os = "macos")]
            let result = service::import_note(&path, &config, &project)
                .map(|mut n| {
                    n.placeholder = Some(true);
                    (Box::new(n), true)
                })
                .map_err(|e| e.to_string());
            #[cfg(windows)]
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
                    let dir = folder(&n.id);
                    let dest = dir
                        .join("import")
                        .with_extension(path.extension().unwrap_or_default());
                    let copied = n.save().is_ok() && std::fs::copy(&path, dest).is_ok();
                    (Box::new(n), copied)
                })
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::Imported(result));
        });
    }
    fn check_name(&mut self, text: &str, finalized: bool) {
        #[cfg(target_os = "macos")]
        if self.config.alerts_off || self.clock.is_paused() || self.stopping {
            return;
        }
        if self.last_alert.elapsed().as_secs() < 12 {
            return;
        }
        #[cfg(windows)]
        let matched = self
            .config
            .names
            .split([',', '，', '、'])
            .map(str::trim)
            .any(|s| !s.is_empty() && text.contains(s));
        #[cfg(windows)]
        let _ = finalized;
        #[cfg(target_os = "macos")]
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
            #[cfg(windows)]
            self.ai(String::new());
            #[cfg(target_os = "macos")]
            self.run_minutes(minutes::Lane::Final, false, 0);
        }
    }
    fn events(&mut self, ctx: &egui::Context) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                #[cfg(target_os = "macos")]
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
                    #[cfg(target_os = "macos")]
                    if !self.config.key.is_empty() {
                        if let Some(i) = self.notes.iter().position(|n| n.id == key && !n.active) {
                            self.run_minutes(minutes::Lane::Final, false, i);
                        }
                    }
                    #[cfg(windows)]
                    if !self.config.key.is_empty()
                        && self.notes.get(self.selected).is_some_and(|n| n.id == key)
                        && !self.notes[self.selected].lines.is_empty()
                    {
                        self.ai(String::new())
                    }
                }
                #[cfg(target_os = "macos")]
                Event::Level(v) => self.level = v,
                #[cfg(target_os = "macos")]
                Event::LiveVoice(label, name) => {
                    if let Some(n) = self.notes.first_mut().filter(|n| n.active) {
                        n.names.entry(label).or_insert(name);
                        self.dirty = true;
                    }
                }
                Event::Notice(s) | Event::SavedError(s) => self.status = s,
                Event::Draft(me, text) => {
                    #[cfg(target_os = "macos")]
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
                        #[cfg(target_os = "macos")]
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
                    #[cfg(target_os = "macos")]
                    if self.clock.is_paused() {
                        continue;
                    }
                    if self.stop.is_some() && !self.stopping && self.notes[0].id == key {
                        self.notes[0].photos.push(photo);
                        self.dirty = true
                    }
                }
                Event::Stopped => {
                    #[cfg(target_os = "macos")]
                    {
                        self.watches = Default::default();
                        self.alert.clear();
                        self.minutes.invalidate();
                    }
                    self.stop = None;
                    self.stopping = false;
                    self.drafts = Default::default();
                    self.notes[0].active = false;
                    #[cfg(target_os = "macos")]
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
                #[cfg(target_os = "macos")]
                Event::Minutes(reply) => self.receive_minutes(*reply),
                #[cfg(target_os = "macos")]
                Event::Transcribed(id, result) => self.transcribed(&id, result),
                #[cfg(windows)]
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
                        Ok((n, copied)) => {
                            self.flush();
                            self.status.clear();
                            if !copied {
                                self.status = "未能复制原录音".into()
                            }
                            self.notes.insert(0, *n);
                            self.open(0);
                            self.dirty = true;
                            #[cfg(target_os = "macos")]
                            self.finish_document();
                            #[cfg(windows)]
                            if !self.config.key.is_empty() {
                                self.ai(String::new())
                            }
                        }
                    }
                }
                #[cfg(target_os = "macos")]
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
                #[cfg(windows)]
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
        #[cfg(target_os = "macos")]
        self.tick_minutes();
        #[cfg(windows)]
        if self.stop.is_some()
            && !self.stopping
            && !self.busy
            && !self.config.key.is_empty()
            && self.last_ai.elapsed().as_secs() >= 60
            && self.notes[0].lines.len() > self.asked
        {
            self.ai(String::new())
        }
        #[cfg(target_os = "macos")]
        if !self.scanning
            && (self.config.detect
                || matches!(self.mac.dialog, Some(desktop::Dialog::Window))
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
        #[cfg(windows)]
        if self.stop.is_none() && self.page == Page::Home && self.last_scan.elapsed().as_secs() >= 4
        {
            self.last_scan = Instant::now();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Event::Windows(window::windows()));
            });
        }
        #[cfg(target_os = "macos")]
        if self.watches.hits.len() > self.mac.last_hits {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Critical,
            ));
        }
        #[cfg(target_os = "macos")]
        {
            self.mac.last_hits = self.watches.hits.len();
        }
        if !self.alert.is_empty() && self.last_alert.elapsed().as_millis() < 160 {
            #[cfg(target_os = "macos")]
            if self.config.strong_alert {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Critical,
                ));
            }
            #[cfg(windows)]
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
        ctx.request_repaint_after(Duration::from_millis(if self.stop.is_some() {
            160
        } else {
            700
        }));
    }
    #[cfg(windows)]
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
                ui.horizontal_wrapped(|ui| {
                    ui.label(if self.config.speech.trim().is_empty() {
                        "仅在本机录音 · 在设置中启用转写"
                    } else {
                        "豆包 2.0 · 电脑声音将用于实时转写"
                    });
                    if invite::Invitation::available()
                        && ui.link(self.invitation.shortcut()).clicked()
                    {
                        self.page = Page::Settings;
                        self.invitation.focus();
                    }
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
    #[cfg(windows)]
    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("模型与服务");
        self.invitation.panel(
            ui,
            &mut self.config,
            self.busy || self.stopping || self.stop.is_some(),
        );
        let c = &mut self.config;
        if !self.invitation.active() {
            for (label, s, secret) in [
                ("豆包语音 API Key", &mut c.speech, true),
                ("模型服务地址", &mut c.base, false),
                ("模型名称", &mut c.model, false),
                ("模型 API Key", &mut c.key, true),
            ] {
                ui.label(label);
                ui.add(
                    egui::TextEdit::singleline(s)
                        .desired_width(550.)
                        .password(secret),
                );
            }
        }
        ui.label("点名提醒 · 名字和昵称");
        ui.add(egui::TextEdit::singleline(&mut c.names).desired_width(550.));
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
            self.status = match write(
                &root().join("settings.json"),
                self.invitation.personal_config(c).as_ref(),
            ) {
                Ok(()) => "设置已保存".into(),
                Err(e) => e.to_string(),
            }
        }
    }
    #[cfg(target_os = "macos")]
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
    #[cfg(windows)]
    fn play(&mut self, t: f64, me: bool, duration: Option<f64>) -> anyhow::Result<()> {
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
        let mut decoder = rodio::Decoder::new(std::io::BufReader::new(std::fs::File::open(path)?))?;
        if t > 0. {
            decoder
                .try_seek(Duration::try_from_secs_f64(t)?)
                .map_err(|_| anyhow::anyhow!("无法定位录音时间"))?;
        }
        if let Some(length) = duration {
            sink.append(decoder.take_duration(Duration::try_from_secs_f64(length.max(0.1))?));
        } else {
            sink.append(decoder);
        }
        self.player = Some((stream, sink));
        Ok(())
    }
    #[cfg(windows)]
    fn meeting(&mut self, ui: &mut egui::Ui) {
        let i = self.selected;
        if self.player.as_ref().is_some_and(|(_, sink)| sink.empty()) {
            self.player = None;
        }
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
                    if let Err(e) = self.play(0., false, None) {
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
                #[cfg(target_os = "macos")]
                if n.lines.is_empty() && self.drafts.iter().all(String::is_empty) {
                    ui.label(if n.active {
                        if self.config.speech.trim().is_empty() {
                            "正在本机录音，未开启实时转写"
                        } else {
                            "等待第一段发言…"
                        }
                    } else {
                        "本场没有转写内容"
                    });
                }
                for draft in &self.drafts {
                    if !draft.is_empty() {
                        ui.weak(draft);
                    }
                }
                if let Some((k, v, line)) = &mut self.rename {
                    let mut done = false;
                    ui.horizontal_wrapped(|ui| {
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
                            play = Some((l.start, l.speaker == "我", l.end - l.start))
                        }
                        ui.add(egui::Label::new(&l.text).wrap().selectable(true));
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
                self.phone(ui);
            }
            _ => {
                for p in self.notes[i].photos.iter().rev() {
                    draw_photo(ui, p, &mut self.images)
                }
            }
        }
        if let Some((start, me, length)) = play {
            if let Err(e) = self.play(start, me, Some(length)) {
                self.status = e.to_string()
            }
        }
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
}
fn can_register(n: &Note, l: &Line) -> bool {
    #[cfg(target_os = "macos")]
    let track = library::track(&folder(&n.id), false);
    #[cfg(windows)]
    let track = folder(&n.id).join("system.wav");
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
    #[cfg(target_os = "macos")]
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        if let Some(rx) = &self.library_loading {
            match rx.try_recv() {
                Ok(loaded) => {
                    self.notes = loaded.notes;
                    if !loaded.notice.is_empty() {
                        self.status = loaded.notice;
                    }
                    self.library_loading = None;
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
        #[cfg(target_os = "macos")]
        {
            let busy = self.stop.is_some() || self.stopping || self.busy;
            self.updater.tick(busy);
            self.desktop(ctx);
            self.updater
                .show(ctx, self.stop.is_some() || self.stopping || self.busy);
        }
        #[cfg(windows)]
        egui::SidePanel::left("navigation")
            .exact_width(145.)
            .show(ctx, |ui| {
                ui.add_space(24.);
                ui.heading(NAME);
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
                        self.invitation.clear();
                        self.status.clear();
                    }
                }
            });
        #[cfg(windows)]
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(12.);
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
                ui.horizontal_wrapped(|ui| {
                    ui.label(&self.status);
                    #[cfg(target_os = "macos")]
                    if self.status.contains("录音")
                        && self.status.contains("权限")
                        && ui.link("打开隐私设置").clicked()
                    {
                        let _ = std::process::Command::new("open")
                            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy")
                            .spawn();
                    }
                    if ui.small_button("关闭").clicked() {
                        self.status.clear();
                    }
                });
            }
            egui::ScrollArea::vertical()
                .id_salt((self.page as usize, self.tab, self.selected))
                .show(ui, |ui| match self.page {
                    Page::Home => self.home(ui),
                    Page::Settings => self.settings(ui),
                    Page::Meeting => self.meeting(ui),
                    Page::Tasks => {
                        ui.heading("行动项");
                        if self.notes.iter().all(|n| n.tasks.is_empty()) {
                            ui.weak("还没有行动项");
                        }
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
