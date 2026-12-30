use super::*;
use egui::{pos2, vec2, Align2, Id, Pos2, Rect};
#[path = "desktop/paint.rs"]
mod paint;
pub(crate) use paint::install_fonts;
use paint::*;
mod components;
mod notices;
pub(crate) use components::inline_message;
use components::*;
#[path = "desktop/assistant.rs"]
mod assistant;
#[path = "desktop/completion.rs"]
mod completion;
#[path = "desktop/dictionary.rs"]
mod dictionary;
#[path = "desktop/gallery.rs"]
mod gallery;
#[path = "desktop/home.rs"]
mod home_view;
pub(crate) use gallery::Gallery;
#[path = "desktop/document.rs"]
mod document;
#[path = "desktop/excerpt.rs"]
mod excerpt;
#[path = "desktop/export.rs"]
mod export_view;
#[path = "desktop/materials.rs"]
mod material_view;
#[path = "desktop/meeting.rs"]
mod meeting_view;
#[path = "desktop/panels.rs"]
mod panels;
#[path = "desktop/settings.rs"]
mod settings;
const EDGE: Color32 = Color32::from_rgb(211, 219, 233);
const CANVAS: Color32 = Color32::WHITE;
const SUBTLE: Color32 = Color32::from_rgb(245, 247, 251);
const HOVER: Color32 = Color32::from_rgb(238, 243, 251);
const PRESS: Color32 = Color32::from_rgb(26, 75, 181);
const ACCENT_HOVER: Color32 = Color32::from_rgb(31, 83, 191);
const TINT: Color32 = Color32::from_rgb(192, 213, 252);
const CLEAR: Color32 = Color32::TRANSPARENT;
const RAIL: f32 = 80.;
const TOP: f32 = 56.;

use egui::{Align, Button, Frame, Layout, Margin, Stroke, TextEdit, TextStyle, Ui};

pub(crate) const ACCENT: Color32 = Color32::from_rgb(26, 96, 216);
pub(crate) const INK: Color32 = Color32::from_rgb(29, 39, 55);
pub(crate) const MUTED: Color32 = Color32::from_rgb(83, 100, 125);
const PALE: Color32 = Color32::from_rgb(232, 241, 255);
const LINE: Color32 = Color32::from_rgb(228, 233, 243);
const WHITE: Color32 = Color32::WHITE;

pub fn setup(ctx: &egui::Context, style: &mut egui::Style) {
    ctx.set_theme(egui::Theme::Light);
    style.visuals = egui::Visuals::light();
    style.visuals.panel_fill = CANVAS;
    style.visuals.window_fill = WHITE;
    style.visuals.extreme_bg_color = WHITE;
    style.visuals.hyperlink_color = ACCENT;
    style.visuals.override_text_color = None;
    style.visuals.selection.bg_fill = TINT;
    style.visuals.faint_bg_color = SUBTLE;
    style.visuals.slider_trailing_fill = true;
    style.visuals.window_stroke = Stroke::new(1.0_f32, EDGE);
    style.visuals.text_cursor.stroke.color = ACCENT;
    style.visuals.window_shadow.color = Color32::from_black_alpha(18);
    style.visuals.popup_shadow.color = Color32::from_black_alpha(18);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    let w = &mut style.visuals.widgets;
    w.inactive.fg_stroke.color = INK;
    w.noninteractive.fg_stroke.color = INK;
    w.hovered.fg_stroke.color = ACCENT;
    w.active.fg_stroke.color = INK;
    w.noninteractive.bg_fill = WHITE;
    w.inactive.weak_bg_fill = WHITE;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, EDGE);
    w.inactive.bg_fill = LINE;
    w.open.weak_bg_fill = PALE;
    w.open.bg_fill = PALE;
    w.open.fg_stroke.color = ACCENT;
    w.open.bg_stroke = Stroke::new(1.0_f32, TINT);
    w.hovered.bg_fill = HOVER;
    w.active.bg_fill = PALE;
    w.hovered.weak_bg_fill = SUBTLE;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(143, 167, 212));
    w.active.weak_bg_fill = PALE;
    w.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    for state in [
        &mut w.inactive,
        &mut w.active,
        &mut w.hovered,
        &mut w.open,
        &mut w.noninteractive,
    ] {
        state.corner_radius = 8.into();
        state.expansion = 0.;
    }
    for (key, size) in [
        (TextStyle::Body, 14.),
        (TextStyle::Button, 14.),
        (TextStyle::Small, 12.),
        (TextStyle::Heading, 22.),
    ] {
        let heading = key == TextStyle::Heading;
        style.text_styles.insert(key, font(size, heading));
    }
    style.visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    style.spacing.interact_size = Vec2::new(32., 32.);
    style.spacing.icon_width = 18.;
    style.spacing.item_spacing = Vec2::new(12., 12.);
    style.spacing.text_edit_width = 270.;
    style.spacing.icon_spacing = 8.;
}

pub(crate) fn library_progress(ui: &mut Ui) {
    let area = ui.max_rect();
    Art::Notes.draw(ui, area.center() - vec2(0., 32.), 72.);
    let mut row = child(
        ui,
        Rect::from_center_size(area.center() + vec2(0., 28.), vec2(144., 34.)),
        "loading-library",
    );
    loading(&mut row, "正在打开会议库");
}

pub(crate) fn sheet() -> Frame {
    Frame::new().fill(WHITE).inner_margin(19)
}

fn card() -> Frame {
    Frame::new()
        .fill(WHITE)
        .corner_radius(12)
        .stroke(Stroke::new(1.0_f32, LINE))
        .inner_margin(22)
}

/// Keep native checkbox semantics, including keyboard focus, and tint just the mark.
pub(crate) fn checkbox(ui: &mut Ui, checked: &mut bool, text: RichText) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().icon_width = 15.;
        ui.spacing_mut().icon_width_inner = 9.;
        let widgets = &mut ui.visuals_mut().widgets;
        for state in [
            &mut widgets.inactive,
            &mut widgets.active,
            &mut widgets.hovered,
            &mut widgets.noninteractive,
        ] {
            state.corner_radius = 4.into();
            if *checked {
                state.bg_fill = ACCENT;
                state.bg_stroke = Stroke::NONE;
                state.fg_stroke = Stroke::new(1.7_f32, WHITE);
            } else {
                state.bg_fill = WHITE;
                state.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(160, 176, 205));
            }
        }
        let response = ui
            .checkbox(checked, text)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.has_focus() {
            ui.painter().rect_stroke(
                response.rect.expand(2.),
                5,
                Stroke::new(1.0_f32, ACCENT),
                egui::StrokeKind::Outside,
            );
        }
        response
    })
    .inner
}

fn primary(text: &str) -> Button<'_> {
    Button::new(label(text, 14., true, WHITE))
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .min_size(Vec2::new(128., 36.))
        .corner_radius(8)
}

#[derive(Clone, Copy)]
pub(super) enum Dialog {
    Setup,
    Project(Option<usize>),
    Window,
    Materials,
    Names,
    Phone,
    Notice,
    ImportSetup,
    Transcribe,
    Rename,
}
struct TaskChange {
    meeting: String,
    task: String,
    done: bool,
    at: Instant,
}
pub(super) struct State {
    pub previous: Page,
    pub exporting: bool,
    pub exported: Option<std::path::PathBuf>,
    pub tracks: Vec<recording::Track>,
    pub last_hits: usize,
    pub assistant: bool,
    pub(super) chat: assistant::Chat,
    pub(super) excerpt: Option<excerpt::Excerpt>,
    replies: HashMap<String, completion::Reply>,
    pub(super) dialog: Option<Dialog>,
    input: String,
    filter: usize,
    pub(super) project_filter: String,
    settings: usize,
    services: settings::Services,
    pub meeting_settings: bool,
    return_from_settings: Option<Page>,
    pub loading_files: Option<String>,
    pub finish_after_files: bool,
    material_message: String,
    hidden_material_warning: Option<String>,
    dialog_focus: bool,
    pub(super) dict: dictionary::Dictionary,
    task_filter: usize,
    pub(super) search_result: Option<String>,
    search_focus: bool,
    incidents: notices::Incidents,
    success: Option<(String, Instant)>,
    task_undo: Option<TaskChange>,
}
impl State {
    fn confirm(&mut self, message: &str) {
        self.success = Some((message.to_owned(), Instant::now()));
    }
}
impl Default for State {
    fn default() -> Self {
        Self {
            previous: Page::Home,
            exporting: false,
            exported: None,
            tracks: Vec::new(),
            last_hits: 0,
            assistant: false,
            chat: Default::default(),
            excerpt: None,
            replies: HashMap::new(),
            dialog: None,
            input: String::new(),
            filter: 0,
            project_filter: String::new(),
            settings: 1,
            services: Default::default(),
            meeting_settings: false,
            return_from_settings: None,
            loading_files: None,
            finish_after_files: false,
            material_message: String::new(),
            hidden_material_warning: None,
            dialog_focus: false,
            dict: Default::default(),
            task_filter: 0,
            search_result: None,
            search_focus: false,
            success: None,
            incidents: Default::default(),
            task_undo: None,
        }
    }
}

fn date(time: f64, format: &str) -> String {
    use chrono::{Datelike, Local};
    let Some(time) = chrono::DateTime::from_timestamp_millis((time * 1000.) as i64) else {
        return String::new();
    };
    let local = time.with_timezone(&Local);
    match format {
        "M月d日  EEE" => format!(
            "{}月{}日  周{}",
            local.month(),
            local.day(),
            ["一", "二", "三", "四", "五", "六", "日"]
                [local.weekday().num_days_from_monday() as usize]
        ),
        "MM-dd  HH:mm" => local.format("%m-%d  %H:%M").to_string(),
        _ => local.format("%m-%d %H:%M").to_string(),
    }
}

impl App {
    fn go(&mut self, page: Page) {
        if self.stop.is_some() {
            return;
        }
        self.flush();
        let show_invite = self.invitation.active() || self.invitation.has_error();
        if self.page == Page::Settings {
            self.invitation.clear();
        }
        self.ui_state.services.reset_editor();
        if page == Page::Settings {
            self.ui_state.services.pane = if show_invite {
                settings::Pane::Invite
            } else {
                settings::Pane::Models
            };
        }
        self.share = None;
        self.qr = None;
        self.player = None;
        self.ui_state.excerpt = None;
        self.rename = None;
        self.alert.clear();
        if self.ui_state.return_from_settings != Some(page) {
            self.clear_incidents();
        }
        self.status.clear();
        self.ui_state.dialog = None;
        self.reader.stop();
        self.ui_state.meeting_settings = false;
        self.ui_state.success = None;
        self.ui_state.task_undo = None;
        self.ui_state.dict.voice_opened = false;
        let returning = (self.page == Page::Meeting && self.ui_state.previous == page)
            || self.ui_state.return_from_settings == Some(page);
        self.ui_state.return_from_settings = None;
        self.page = page;
        self.images.clear();
        if !returning && page != Page::Library {
            self.ui_state.project_filter.clear();
        }
        if !returning {
            self.query.clear();
            self.ui_state.filter = 0;
        }
    }
    fn dialog(&mut self, d: Dialog, initial: String) {
        if matches!(d, Dialog::Window) {
            self.last_scan = Instant::now()
                .checked_sub(Duration::from_secs(5))
                .unwrap_or_else(Instant::now);
        }
        self.ui_state.material_message.clear();
        self.ui_state.hidden_material_warning = None;
        self.ui_state.dialog_focus = true;
        self.ui_state.input = initial;
        self.ui_state.dialog = Some(d);
    }
    fn save_config(&mut self, notice: bool) {
        match self
            .preferences
            .save(&self.invitation.personal_config(&self.config))
        {
            Ok(()) if notice => self.feedback("设置已保存"),
            Err(e) => self.status = e.to_string(),
            _ => {}
        }
    }
    pub(crate) fn feedback(&mut self, message: &str) {
        self.ui_state.confirm(message);
    }
    fn projects(&self) -> Vec<String> {
        let mut list = self.config.projects.clone();
        list.extend(self.notes.iter().map(|n| n.project.clone()));
        list.extend(self.config.words.keys().cloned());
        list.retain(|s| !s.trim().is_empty());
        list.sort();
        list.dedup();
        list
    }

    pub fn desktop(&mut self, ctx: &egui::Context) {
        self.collect_replies(ctx);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let area = Rect::from_min_max(pos2(RAIL, 0.), full.max);
                if self.page != Page::Meeting {
                    self.ui_state.dict.refresh(&self.config, &self.notes);
                }
                self.rail(ui, full);
                if !self.config.detect {
                    self.meeting_prompt = None;
                }
                if self.page == Page::Meeting {
                    if self.ui_state.meeting_settings {
                        line(ui, pos2(RAIL, TOP), pos2(area.right(), TOP));
                        let back = box_at(area.left() + 15., 10., 128., 36.);
                        let hit = target(ui, back, "return-to-chat");
                        icon(
                            ui,
                            back.left_center() + vec2(12., 0.),
                            "chevron.left",
                            14.,
                            ACCENT,
                        );
                        left(
                            ui,
                            back.left_center() + vec2(26., 0.),
                            "返回会议",
                            14.,
                            true,
                            ACCENT,
                        );
                        hit.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "返回会议")
                        });
                        if hit.clicked()
                            || (self.ui_state.dialog.is_none()
                                && !ui.memory(|m| m.any_popup_open())
                                && ui.input(|i| i.key_pressed(egui::Key::Escape)))
                        {
                            self.ui_state.meeting_settings = false;
                            self.ui_state.services.reset_editor();
                            self.ui_state.chat.focus = true;
                        }
                        let y = TOP;
                        self.settings_view(ui, Rect::from_min_max(pos2(area.left(), y), area.max));
                    } else {
                        self.detail(ui, area);
                    }
                } else {
                    self.top(ui, area);
                    let top = TOP;
                    let r = Rect::from_min_max(pos2(RAIL, top), area.max);
                    if self.page == Page::Dictionary {
                        let mut dict = std::mem::take(&mut self.ui_state.dict);
                        dict.show(self, ui, r);
                        self.ui_state.dict = dict;
                        return;
                    }
                    let r = r.shrink2(vec2(((r.width() - 1240.) * 0.5).max(0.), 0.));
                    if self.page == Page::Settings {
                        self.settings_view(ui, r);
                        return;
                    }
                    let mut content = child(ui, r, "workspace");
                    let pad = (r.width() * 0.042)
                        .clamp(18., 60.)
                        .max((r.width() - 1120.) * 0.5);
                    egui::ScrollArea::vertical()
                        .id_salt(("page", self.page as usize))
                        .auto_shrink([false, false])
                        .show(&mut content, |ui| {
                            let h = if r.height() < 625. { 16 } else { 24 };
                            Frame::new()
                                .inner_margin(Margin::symmetric(pad.round() as i8, h))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width().min(1120.));
                                    match self.page {
                                        Page::Home => self.home(ui),
                                        Page::Library => self.library(ui, false),
                                        Page::Settings => unreachable!(),
                                        Page::Dictionary => unreachable!(),
                                        Page::Tasks => self.tasks(ui),
                                        Page::Meeting => {}
                                    }
                                });
                        });
                }
            });
        self.show_dialog(ctx);
        self.show_notices(ctx);
    }
    fn rail(&mut self, ui: &mut Ui, r: Rect) {
        let bg = box_at(0., 0., RAIL, r.height());
        tile(ui, bg, 0, SUBTLE, CLEAR);
        line(ui, bg.right_top(), bg.right_bottom());
        fish(ui, pos2(40., 74.), 40.);
        let live = self.stop.is_some();
        let selected = if self.ui_state.meeting_settings {
            Page::Settings
        } else if self.page == Page::Meeting {
            Page::Library
        } else {
            self.page
        };
        if live {
            let y = (r.height() * 0.35).max(140.);
            if !self.stopping && !self.clock.is_paused() && self.level < 0. {
                let mut connecting = child(ui, box_at(32., y - 8., 16., 16.), "connect-audio");
                connecting.add(egui::Spinner::new().size(16.).color(ACCENT));
            } else if self.stopping || self.clock.is_paused() {
                icon(
                    ui,
                    pos2(40., y),
                    if self.stopping {
                        "doc.text"
                    } else {
                        "pause.fill"
                    },
                    13.,
                    MUTED,
                );
            } else {
                ui.painter()
                    .circle_filled(pos2(40., y), 4., Color32::from_rgb(226, 53, 69));
            }
            center(
                ui,
                pos2(40., y + 23.),
                &stamp(self.clock.elapsed()),
                12.,
                true,
                INK,
            );
            tile(ui, box_at(14., y + 40., 52., 4.), 2, EDGE, CLEAR);
            if self.level > 0. && !self.stopping && !self.clock.is_paused() {
                tile(
                    ui,
                    box_at(14., y + 40., 52. * self.level, 4.),
                    2,
                    ACCENT,
                    CLEAR,
                );
            }
            if !self.stopping && !self.ui_state.meeting_settings {
                let capturing = self.capture.is_some();
                if rail_button(
                    ui,
                    y + 63.,
                    if capturing {
                        "切换窗口"
                    } else {
                        "选择窗口"
                    },
                    "rectangle.on.rectangle",
                    capturing,
                ) {
                    self.pick_window();
                }
                let count = self.notes[self.selected].materials.len();
                let name = if count == 0 {
                    "添加材料".to_owned()
                } else {
                    format!("材料 {count}")
                };
                if rail_button(ui, y + 130., &name, "doc.badge.arrow.up", false) {
                    self.dialog(Dialog::Materials, String::new());
                }
            }
        } else {
            for (p, y, name, symbol) in [
                (Page::Home, 111., "首页", "house"),
                (Page::Library, 179., "会议库", "tray"),
                (Page::Tasks, 247., "待办", "checkmark.circle"),
                (Page::Dictionary, r.bottom() - 142., "词典和声纹库", "book"),
                (Page::Settings, r.bottom() - 74., "设置", "gearshape"),
            ] {
                let clicked = rail_button(ui, y, name, symbol, selected == p);
                if p == Page::Dictionary && self.ui_state.dict.pending() > 0 {
                    let badge = pos2(58., y + 10.);
                    let count = self.ui_state.dict.pending();
                    tile(
                        ui,
                        Rect::from_center_size(badge, vec2(if count > 9 { 24. } else { 17. }, 17.)),
                        9,
                        ACCENT,
                        CLEAR,
                    );
                    center(
                        ui,
                        badge,
                        &if count > 99 {
                            "99+".into()
                        } else {
                            count.to_string()
                        },
                        10.,
                        true,
                        WHITE,
                    );
                }
                if clicked && !self.busy && self.page != p {
                    self.go(p);
                }
            }
        }
    }
    fn top(&mut self, ui: &mut Ui, area: Rect) {
        let x = area.left() + 23.;
        let r = box_at(area.left(), 0., area.width(), TOP);
        let title = match self.page {
            Page::Home => "FishMeeting",
            Page::Library => "会议库",
            Page::Tasks => "待办",
            Page::Dictionary => "词典和声纹库",
            _ => "设置",
        };
        tile(ui, r, 0, WHITE, CLEAR);
        let mut title_x = x;
        if let Some(previous) = self
            .ui_state
            .return_from_settings
            .filter(|_| self.page == Page::Settings)
        {
            let back = box_at(x - 8., 10., 110., 36.);
            let text = match previous {
                Page::Home => "返回首页",
                Page::Library => "返回会议库",
                Page::Dictionary if self.ui_state.dict.tab == 1 => "返回声纹库",
                Page::Dictionary => "返回词典",
                _ => "返回",
            };
            let hit = target(ui, back, "settings-back");
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
            icon(
                ui,
                back.left_center() + vec2(11., 0.),
                "chevron.left",
                14.,
                ACCENT,
            );
            left(
                ui,
                back.left_center() + vec2(25., 0.),
                text,
                14.,
                true,
                ACCENT,
            );
            if hit.clicked()
                || (self.ui_state.dialog.is_none()
                    && !ui.memory(|m| m.any_popup_open())
                    && !ui.ctx().wants_keyboard_input()
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
            {
                self.go(previous);
                return;
            }
            title_x += 116.;
        }
        let name = left(ui, pos2(title_x, 29.), title, 17., true, INK);
        line(ui, r.left_bottom(), r.right_bottom());
        if self.page == Page::Tasks {
            self.task_tabs(ui, box_at(area.right() - 354., 8., 330., 40.));
        }
        if self.page == Page::Dictionary {
            self.ui_state
                .dict
                .tabs(ui, box_at(area.right() - 288., 8., 264., 40.));
        }
        if self.page == Page::Home || self.page == Page::Library {
            if self.page == Page::Home {
                left(
                    ui,
                    pos2(name.right() + 14., 29.),
                    &date(now(), "M月d日  EEE"),
                    13.,
                    false,
                    MUTED,
                );
            }
            let search_end = if self.page == Page::Library {
                let mut import = child(
                    ui,
                    box_at(r.right() - 140., 11., 116., 34.),
                    "import-recording",
                );
                if self.busy {
                    loading(&mut import, "转写中");
                } else if import
                    .add_sized(vec2(116., 34.), primary("导入录音"))
                    .clicked()
                {
                    self.import_recording(None);
                }
                r.right() - 152.
            } else {
                r.right() - 24.
            };
            let search = box_at(search_end - 328., 11., 328., 34.);
            let old = self.query.clone();
            let key = Id::new("search");
            if self.ui_state.dialog.is_none()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F))
            {
                self.ui_state.search_focus = true;
            }
            tile(
                ui,
                search,
                8,
                SUBTLE,
                if ui.memory(|m| m.has_focus(key)) {
                    ACCENT
                } else {
                    CLEAR
                },
            );
            icon(
                ui,
                search.left_center() + vec2(18., 0.),
                "magnifyingglass",
                15.,
                MUTED,
            );
            let response = field(
                ui,
                box_at(search.left() + 34., search.top(), search.width() - 86., 34.),
                "search",
                &mut self.query,
                "搜索会议或原话",
            );
            if self.ui_state.search_focus {
                response.request_focus();
                self.ui_state.search_focus = false;
            }
            if self.query.is_empty() && !response.has_focus() {
                if let Some(key) = crate::platform::COMMAND_KEY_LABEL {
                    center(
                        ui,
                        search.right_center() - vec2(26., 0.),
                        &format!("{key} F"),
                        11.,
                        true,
                        MUTED,
                    );
                } else {
                    icon(
                        ui,
                        search.right_center() - vec2(30., 0.),
                        "command",
                        12.,
                        MUTED,
                    );
                    center(
                        ui,
                        search.right_center() - vec2(16., 0.),
                        "F",
                        12.,
                        true,
                        MUTED,
                    );
                }
            } else if !self.query.is_empty() {
                let clear =
                    Rect::from_center_size(search.right_center() - vec2(18., 0.), Vec2::splat(27.));
                icon(ui, clear.center(), "xmark.circle.fill", 14., MUTED);
                let reset = target(ui, clear, "clear-search");
                reset.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "清空搜索")
                });
                if reset.on_hover_text("清空搜索").clicked()
                    || (self.ui_state.dialog.is_none()
                        && ui.input(|i| i.key_pressed(egui::Key::Escape)))
                {
                    self.query.clear();
                }
            }
            if self.query != old {
                self.ui_state.filter = 0;
            }
        }
    }
}
fn rail_button(ui: &mut Ui, y: f32, title: &str, symbol: &str, active: bool) -> bool {
    let long = title.chars().count() > 4;
    let width = if long { RAIL } else { 62. };
    let r = box_at((RAIL - width) * 0.5, y, width, 60.);
    let res = target(ui, r, ("rail", title));
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    let c = if active || res.hovered() {
        ACCENT
    } else {
        MUTED
    };
    if active {
        tile(ui, r.shrink2(vec2(3., 2.)), 9, PALE, CLEAR);
    } else if res.hovered() {
        tile(ui, r.shrink2(vec2(2., 2.)), 10, HOVER, CLEAR);
    }
    let symbol = if active && title != "转写" {
        format!("{symbol}.fill")
    } else {
        symbol.into()
    };
    icon(ui, r.center() - vec2(0., 9.), &symbol, 21., c);
    center(
        ui,
        r.center() + vec2(0., 14.),
        title,
        if long { 11. } else { 12. },
        active,
        c,
    );
    res.clicked()
}

#[cfg(test)]
mod journeys;
#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event as Input, Key, Modifiers, PointerButton, RawInput};
    pub(super) fn frame(ctx: &Context, app: &mut App, events: Vec<Input>) {
        let mut events = events;
        if let Some(Input::Key { key, modifiers, .. }) = events.last() {
            events.push(Input::Key {
                key: *key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: *modifiers,
            });
        }
        let input = RawInput {
            screen_rect: Some(box_at(0., 0., 1240., 800.)),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.desktop(ctx));
    }
    fn click(ctx: &Context, app: &mut App, x: f32, y: f32) {
        click_button(ctx, app, pos2(x, y), PointerButton::Primary);
    }
    pub(super) fn click_button(ctx: &Context, app: &mut App, pos: Pos2, button: PointerButton) {
        frame(ctx, app, vec![Input::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                ctx,
                app,
                vec![Input::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        frame(ctx, app, vec![]);
    }
    pub(super) fn press(key: Key, modifiers: Modifiers) -> Input {
        Input::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    #[test]
    fn live_title_hit_area_ime_and_model_picker() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        let mut n = Note::new("ABC", "");
        n.active = true;
        app.notes = vec![n];
        app.open(0);
        app.stop = Some(Default::default());
        app.ui_state.assistant = true;
        app.ui_state.dialog = None;
        app.status.clear();
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, 280., 28.);
        assert!(app.ui_state.dialog.is_none());
        click(&ctx, &mut app, 114., 28.);
        assert!(matches!(app.ui_state.dialog, Some(Dialog::Rename)));
        app.ui_state.dialog = None;
        app.ui_state.chat.focus = true;
        frame(&ctx, &mut app, vec![]);
        frame(
            &ctx,
            &mut app,
            vec![
                Input::Ime(egui::ImeEvent::Enabled),
                Input::Ime(egui::ImeEvent::Preedit("pin".into())),
            ],
        );
        assert_eq!(app.question, "pin");
        frame(
            &ctx,
            &mut app,
            vec![
                Input::Ime(egui::ImeEvent::Commit("拼".into())),
                press(Key::Enter, Modifiers::NONE),
            ],
        );
        assert_eq!(app.question, "拼");
        assert!(app.ui_state.chat.error.is_none() && app.ui_state.replies.is_empty());
        app.config.key = "fixture".into();
        app.config.model = "fixture-model".into();
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, 1124., 755.);
        assert!(ctx.memory(|m| m.is_popup_open(Id::new("assistant-models"))));
        assert!(app.ui_state.dialog.is_none());
        assert_eq!(app.question, "拼");
        app.stop = None;
    }

    #[test]
    fn settings_tabs_and_invite_work_at_both_window_sizes() {
        use settings::Pane;
        for (width, height) in [(820., 600.), (1240., 800.)] {
            let ctx = Context::default();
            let mut app = App::new(&ctx);
            let draw = |app: &mut App, events| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(box_at(0., 0., width, height)),
                        events,
                        ..Default::default()
                    },
                    |ctx| app.desktop(ctx),
                )
            };
            let find = |app: &mut App, text: &str| {
                draw(app, vec![]);
                let frame = draw(app, vec![]);
                frame
                    .shapes
                    .iter()
                    .find_map(|shape| {
                        if let egui::epaint::Shape::Text(t) = &shape.shape {
                            let pt = t.visual_bounding_rect().center();
                            if t.galley.job.text == text
                                && shape.clip_rect.contains(pt)
                                && pt.x < width
                                && pt.y < height
                            {
                                return Some(pt);
                            }
                        }
                        None
                    })
                    .unwrap_or_else(|| panic!("missing {text} at width {width}"))
            };
            let hit = |app: &mut App, text: &str| {
                let pos = find(app, text);
                draw(app, vec![Input::PointerMoved(pos)]);
                for pressed in [true, false] {
                    draw(
                        app,
                        vec![Input::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        }],
                    );
                }
                draw(app, vec![]);
            };
            for (name, pane) in [
                ("输入邀请码", Some(Pane::Invite)),
                ("自己配置模型", Some(Pane::Providers)),
                ("先用本机录音", None),
            ] {
                let load = shared::fresh_settings();
                app.go(Page::Home);
                (app.preferences, app.config) = load();
                app.offer_setup();
                assert!(matches!(app.ui_state.dialog, Some(Dialog::Setup)));
                hit(&mut app, name);
                assert!(app.ui_state.dialog.is_none());
                if let Some(pane) = pane {
                    assert!(app.page == Page::Settings && app.ui_state.services.pane == pane);
                    if pane == Pane::Invite {
                        find(&mut app, "启用");
                        assert!(ctx.memory(|m| m.focused().is_some()));
                    } else {
                        find(&mut app, "添加服务商");
                    }
                } else {
                    assert!(app.page == Page::Home);
                }
                app.go(Page::Home);
                (app.preferences, app.config) = load();
                assert!(app.config.setup_seen);
                app.offer_setup();
                assert!(app.ui_state.dialog.is_none());
            }
            let load = shared::fresh_settings();
            (app.preferences, app.config) = load();
            let source = shared::Connection {
                name: "DeepSeek".into(),
                vendor: "deepseek".into(),
                base: "https://example.org/v1".into(),
                key: "test".into(),
                models: vec!["flash".into(), "reasoner".into()],
                ..Default::default()
            };
            app.preferences
                .save_connection(&mut app.config, &source, false)
                .unwrap();
            app.offer_setup();
            assert!(app.ui_state.dialog.is_none());
            app.config.model = "flash".into();
            app.config.key = source.key;
            app.config.base = source.base;
            app.save_config(false);
            app.go(Page::Settings);
            let output = draw(&mut app, vec![]);
            let model_labels = output.shapes.iter().filter(|shape| {
                matches!(&shape.shape, egui::epaint::Shape::Text(t) if t.galley.job.text.contains("flash"))
            });
            assert_eq!(model_labels.count(), 1);
            assert!(!output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::epaint::Shape::Text(t) if t.galley.job.text == "声纹库")
            }));
            hit(&mut app, "即时摘要");
            hit(&mut app, "DeepSeek    reasoner");
            (app.preferences, app.config) = load();
            assert_eq!(app.config.for_lane("fast").model, "reasoner");
            assert_eq!(app.config.for_lane("slow").model, "flash");
            assert_eq!(app.config.for_lane("chat").model, "flash");
            assert_eq!(app.config.model, "flash");
            hit(&mut app, "更换这组");
            hit(&mut app, "DeepSeek    reasoner");
            (app.preferences, app.config) = load();
            assert_eq!(app.config.for_lane("chat").model, "reasoner");
            assert_eq!(app.config.model, "reasoner");
            find(&mut app, "统一更换");
            hit(&mut app, "通用");
            find(&mut app, "纪要语言");
            hit(&mut app, "模型与服务");
            assert_eq!(app.ui_state.settings, 1);
            find(&mut app, "管理服务商");
            for (name, part, detail) in [
                ("服务商", Pane::Providers, "添加服务商"),
                ("实时转写", Pane::Live, "豆包语音 API Key"),
                ("录音导入", Pane::Files, "导入录音时使用流式识别"),
                ("纪要朗读", Pane::Voice, "音色列表 ↗"),
                ("使用邀请码", Pane::Invite, "启用"),
            ] {
                hit(&mut app, name);
                assert!(app.ui_state.services.pane == part);
                find(&mut app, detail);
                if part == Pane::Providers {
                    hit(&mut app, "阿里百炼");
                    find(&mut app, "服务商名称");
                }
            }
            assert!(ctx.memory(|m| m.focused().is_some()));
            hit(&mut app, "点名提醒");
            find(&mut app, "名字和昵称");
            hit(&mut app, "词典和声纹库");
            assert!(app.page == Page::Dictionary);
            hit(&mut app, "声纹库");
            assert_eq!(app.ui_state.dict.tab, 1);
            find(&mut app, "火山引擎声纹库");
            app.config.speech = "test-live".into();
            hit(&mut app, "＋ 添加声纹");
            find(&mut app, "选择单人录音");
            hit(&mut app, "录音链接");
            find(&mut app, "HTTPS 链接");
            hit(&mut app, "声纹 ID");
            find(&mut app, "关联已有声纹，姓名从火山引擎读取。");
            hit(&mut app, "取消");
            hit(&mut app, "上传设置");
            find(&mut app, "存储桶");
            hit(&mut app, "取消");
            hit(&mut app, "词典");
            assert_eq!(app.ui_state.dict.tab, 0);
        }
    }

    #[test]
    fn dictionary_search_and_actions() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.config = Config::default();
        app.notes.clear();
        app.page = Page::Dictionary;
        app.config.projects.push("产品".into());
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, 270., 242.);
        frame(&ctx, &mut app, vec![Input::Text("林夏".into())]);
        assert!(app.config.terms("").is_empty());
        frame(&ctx, &mut app, vec![press(Key::Enter, Modifiers::NONE)]);
        assert_eq!(app.config.terms(""), ["林夏"]);
        let (_, c, _) = shared::Preferences::open();
        assert_eq!(c.terms(""), ["林夏"]);
        click(&ctx, &mut app, 302., 90.);
        assert_eq!(app.ui_state.dict.scope, "产品");
        frame(&ctx, &mut app, vec![press(Key::F, Modifiers::COMMAND)]);
        frame(&ctx, &mut app, vec![Input::Text("产品体验".into())]);
        click(&ctx, &mut app, 465., 552.);
        assert_eq!(app.config.terms("产品"), ["产品体验", "林夏"]);
        click(&ctx, &mut app, 252., 300.);
        frame(&ctx, &mut app, vec![]);
        assert!(ctx.memory(|m| m.has_focus(Id::new("word-name"))));
        frame(&ctx, &mut app, vec![press(Key::Escape, Modifiers::NONE)]);
        click(&ctx, &mut app, 1155., 27.);
        assert_eq!(app.ui_state.dict.tab, 1);
        click(&ctx, &mut app, 1050., 28.);
        assert_eq!(app.ui_state.dict.tab, 0);
    }
    #[test]
    fn harvest_jumps_to_source_and_returns_to_scope() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        let mut n = Note::new("测试", "一期");
        n.lines.push(Line {
            words: Default::default(),
            id: id(),
            speaker: "1".into(),
            start: 30.,
            end: 34.,
            text: "我们在讨论北极星指表".into(),
        });
        minutes::apply(&mut n,&serde_json::from_str(r#"{"points":[{"text":"指标"}],"unknownProperNouns":[{"text":"北极星指标","variants":["北极星指表"]}]}"#).unwrap(),&Default::default(),false).unwrap();
        app.notes = vec![n];
        app.config = Config::default();
        app.ui_state.dict.scope = "一期".into();
        app.page = Page::Dictionary;
        frame(&ctx, &mut app, vec![]);
        assert_eq!(app.ui_state.dict.pending(), 1);
        click(&ctx, &mut app, 1000., 389.);
        assert!(app.page == Page::Meeting);
        assert_eq!(app.tab, 1);
        assert_eq!(
            app.ui_state.chat.highlight.as_ref().unwrap().0,
            app.notes[0].lines[0].id
        );
        click(&ctx, &mut app, 125., 26.);
        assert!(app.page == Page::Dictionary);
        assert_eq!(app.ui_state.dict.scope, "一期");
    }
    #[test]
    fn export_menu_follows_document_tab_and_fits_beside_the_assistant() {
        for (width, assistant) in [(1240., false), (920., true), (820., true)] {
            let ctx = Context::default();
            let mut app = App::new(&ctx);
            let mut note = Note::new("演示", "");
            note.points.push(Point {
                text: "示例要点".into(),
                ..Default::default()
            });
            note.lines.push(Line {
                id: id(),
                start: 5.,
                end: 10.,
                speaker: "1".into(),
                text: "示例原文".into(),
                words: Default::default(),
            });
            app.notes = vec![note];
            app.open(0);
            app.ui_state.assistant = assistant;
            app.ui_state.chat.expanded = width == 820.;
            let draw = |app: &mut App, events| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(box_at(0., 0., width, 650.)),
                        events,
                        ..Default::default()
                    },
                    |ctx| app.desktop(ctx),
                )
                .shapes
                .into_iter()
                .filter_map(|s| {
                    let egui::epaint::Shape::Text(t) = s.shape else {
                        return None;
                    };
                    let r = t.visual_bounding_rect();
                    (s.clip_rect.contains(r.center()) && r.right() <= width)
                        .then(|| (t.galley.job.text.trim().to_string(), r))
                })
                .collect::<HashMap<_, _>>()
            };
            for (tab, header) in [(0, "导出会议纪要"), (1, "导出完整转写")] {
                app.tab = tab;
                draw(&mut app, vec![]);
                let labels = draw(&mut app, vec![]);
                let r = labels["导出"];
                assert!(labels["会议画面"].right() < r.left());
                let mut select = |pos| {
                    draw(&mut app, vec![Input::PointerMoved(pos)]);
                    for pressed in [true, false] {
                        draw(
                            &mut app,
                            vec![Input::PointerButton {
                                pos,
                                button: PointerButton::Primary,
                                pressed,
                                modifiers: Modifiers::NONE,
                            }],
                        );
                    }
                    draw(&mut app, vec![]);
                    draw(&mut app, vec![])
                };
                let tool = if tab == 0 {
                    "朗读纪要"
                } else {
                    "重新转写"
                };
                assert!(!labels.contains_key("章节目录"));
                if assistant {
                    assert!(!labels.contains_key("选择模型"));
                    assert!(labels.contains_key("配置模型"));
                }
                if width == 820. {
                    let more = labels["•••"];
                    assert!(more.left() > labels["会议画面"].right() && more.right() < r.left());
                    assert!(!labels.contains_key(tool));
                    let items = select(more.center());
                    assert!(items.contains_key(tool));
                    assert!(items.contains_key(if tab == 0 {
                        "复制纪要"
                    } else {
                        "复制原文"
                    }));
                    select(more.center());
                } else {
                    assert!((labels[tool].center().y - r.center().y).abs() < 5.);
                    assert!(labels[tool].left() > labels["会议画面"].right());
                }
                let menu = select(r.center());
                for text in [header, "Word 文档", ".docx", "Markdown", ".md"] {
                    assert!(menu.contains_key(text), "missing {text} at {width}");
                }
                ctx.memory_mut(|m| m.close_popup());
            }
            app.tab = 4;
            assert!(!draw(&mut app, vec![]).contains_key("导出"));
        }
    }

    #[test]
    fn minutes_timestamp_previews_on_click_and_locates_on_right_click() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        let mut n = Note::new("评审", "");
        n.lines.push(Line {
            id: "speech".into(),
            start: 15.,
            end: 20.,
            text: "一\n二\n三\n四\n五\n六".into(),
            speaker: "A".into(),
            words: Default::default(),
        });
        n.points.push(Point {
            id: "point".into(),
            section: "汇报".into(),
            text: "测试".into(),
            anchor: Some("speech".into()),
            ..Default::default()
        });
        app.notes = vec![n];
        app.open(0);
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, 275., 299.);
        assert_eq!(app.tab, 0);
        assert_eq!(app.ui_state.excerpt.as_ref().unwrap().line, "speech");
        assert!(app.ui_state.chat.jump.is_none());
        // No audio in this fixture. The original line stays readable on failure.
        for _ in 0..100 {
            if app.player.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
            frame(&ctx, &mut app, vec![]);
        }
        assert!(app.ui_state.excerpt.as_ref().unwrap().error.is_some());
        assert!(app.status.is_empty());
        let output = ctx.run(RawInput::default(), |ctx| app.desktop(ctx));
        let (clip, text) = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::epaint::Shape::Text(t) if t.galley.job.text == app.notes[0].lines[0].text => {
                    Some((shape.clip_rect, t))
                }
                _ => None,
            })
            .expect("bubble must show the original transcript");
        assert!(
            text.pos.y + text.galley.size().y <= clip.bottom() + 1.,
            "six rows must fit without clipping"
        );
        frame(&ctx, &mut app, vec![press(Key::Escape, Modifiers::NONE)]);
        assert!(app.ui_state.excerpt.is_none());
        click(&ctx, &mut app, 275., 299.);
        click(&ctx, &mut app, 830., 490.);
        assert!(app.ui_state.excerpt.is_none() && app.player.is_none());
        click(&ctx, &mut app, 275., 299.);
        assert!(app.ui_state.excerpt.is_some());
        click(&ctx, &mut app, 275., 299.);
        assert!(app.ui_state.excerpt.is_none());
        click(&ctx, &mut app, 275., 299.);
        click_button(&ctx, &mut app, pos2(275., 299.), PointerButton::Secondary);
        assert_eq!(app.tab, 1);
        assert!(app.player.is_none() && app.ui_state.excerpt.is_none());
        assert_eq!(
            app.ui_state
                .chat
                .highlight
                .as_ref()
                .map(|(id, _)| id.as_str()),
            Some("speech")
        );
    }
    #[test]
    fn meeting_header_stays_in_place_across_tabs() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        let mut n = Note::new("导航定位测试", "");
        n.active = false;
        for i in 0..4 {
            n.points.push(Point {
                id: id(),
                section: format!("章节 {i}"),
                text: format!("段落 {i}"),
                ..Default::default()
            });
        }
        app.notes = vec![n];
        app.open(0);
        for (width, assistant) in [(820., false), (1240., false), (1600., false), (1600., true)] {
            app.ui_state.assistant = assistant;
            let positions = |app: &mut App, tab| {
                app.tab = tab;
                let output = ctx.run(
                    RawInput {
                        screen_rect: Some(box_at(0., 0., width, 800.)),
                        ..Default::default()
                    },
                    |ctx| app.desktop(ctx),
                );
                ["导航定位测试", "会议纪要", "完整转写", "会议画面"].map(|name| {
                    output
                        .shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::epaint::Shape::Text(t) if t.galley.job.text == name => {
                                Some(t.pos + t.galley.size() * 0.5)
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("missing {name} on tab {tab}"))
                })
            };
            let start = positions(&mut app, 0);
            for tab in [1, 4, 0] {
                for (before, after) in start.into_iter().zip(positions(&mut app, tab)) {
                    assert!(
                        before.distance(after) <= 1.,
                        "width {width}, tab {tab}: {before:?} -> {after:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn minutes_gallery_and_chapter_navigation() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        let mut n = Note::new("测试会议", "");
        n.active = false;
        for i in 0..10 {
            n.photos.push(Photo {
                id: format!("pic-{i}"),
                time: 60. * i as f64,
                jpeg: "bad".into(),
            });
            n.points.push(Point {
                id: format!("item-{i}"),
                section: format!("话题 {i}"),
                text: "讲解数据".into(),
                photo: Some(format!("pic-{i}")),
                ..Default::default()
            });
        }
        let key = Id::new(("reading", &n.id));
        app.notes = vec![n];
        app.open(0);
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, 272., 398.);
        assert_eq!(app.images.current(), Some(0));
        frame(
            &ctx,
            &mut app,
            vec![press(Key::ArrowRight, Modifiers::NONE)],
        );
        assert_eq!(app.images.current(), Some(1));
        frame(&ctx, &mut app, vec![press(Key::Escape, Modifiers::NONE)]);
        assert_eq!(app.images.current(), None);
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, 1060., 349.);
        for _ in 0..45 {
            frame(&ctx, &mut app, vec![]);
        }
        assert_eq!(ctx.data(|d| d.get_temp::<usize>(key)), Some(2));
        click(&ctx, &mut app, 1060., 637.);
        assert_eq!(app.tab, 4);
    }

    #[test]
    fn desktop_interactions() {
        let ctx = Context::default();
        let mut app = App::new(&ctx);
        app.notes.clear();
        app.config = Config::default();
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, 270., 215.);
        assert!(app.mic);
        click(&ctx, &mut app, 270., 215.);
        assert!(!app.mic);
        click(&ctx, &mut app, 630., 168.);
        assert!(matches!(app.ui_state.dialog, Some(Dialog::Project(None))));
        frame(&ctx, &mut app, vec![press(Key::Escape, Modifiers::NONE)]);
        assert!(app.ui_state.dialog.is_none());
        for (page, y) in [
            (Page::Library, 209.),
            (Page::Tasks, 277.),
            (Page::Dictionary, 688.),
            (Page::Settings, 756.),
            (Page::Home, 141.),
        ] {
            click(&ctx, &mut app, 40., y);
            assert!(app.page == page, "navigation at {y}");
        }
        frame(&ctx, &mut app, vec![press(Key::F, Modifiers::COMMAND)]);
        frame(&ctx, &mut app, vec![Input::Text("原话".into())]);
        assert_eq!(app.query, "原话");
        frame(&ctx, &mut app, vec![press(Key::Escape, Modifiers::NONE)]);
        assert!(app.query.is_empty());
        app.notes.push(Note::new("测试会议", ""));
        app.open(0);
        click(&ctx, &mut app, 1065., 28.);
        assert!(app.ui_state.assistant);
        click(&ctx, &mut app, 1179., 186.);
        assert!(app.ui_state.chat.expanded);
        click(&ctx, &mut app, 1179., 186.);
        assert!(!app.ui_state.chat.expanded);
        click(&ctx, &mut app, 920., 705.);
        frame(&ctx, &mut app, vec![Input::Text("问题".into())]);
        assert_eq!(app.question, "问题");
        frame(
            &ctx,
            &mut app,
            vec![
                Input::Ime(egui::ImeEvent::Preedit("wen".into())),
                press(Key::Enter, Modifiers::NONE),
            ],
        );
        assert!(app.ui_state.chat.error.is_none());
        frame(
            &ctx,
            &mut app,
            vec![
                Input::Ime(egui::ImeEvent::Commit("问".into())),
                press(Key::Enter, Modifiers::NONE),
            ],
        );
        assert!(app.ui_state.chat.error.is_none());
        app.question = "问题".into();
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![press(Key::Enter, Modifiers::SHIFT)]);
        assert_eq!(app.question, "问题\n");
        frame(&ctx, &mut app, vec![press(Key::Enter, Modifiers::NONE)]);
        assert!(app.ui_state.chat.error.is_some());
        assert!(app.ui_state.replies.is_empty());
        click(&ctx, &mut app, 1213., 186.);
        assert!(!app.ui_state.assistant);
    }
}
