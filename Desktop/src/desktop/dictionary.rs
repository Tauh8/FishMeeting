use super::*;
use crate::vocabulary::{self as vocab, Entry, Inbox, Suggestion, Vocabulary};
use anyhow::{ensure, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
#[path = "dictionary/people.rs"]
mod people;
#[path = "dictionary/sheets.rs"]
mod sheets;
const RED: Color32 = Color32::from_rgb(195, 56, 65);
const FAINT: Color32 = SUBTLE;
type Selection = BTreeSet<usize>;

#[derive(Default)]
struct Index {
    rows: BTreeMap<String, Vec<Entry>>,
    boxes: BTreeMap<String, Inbox>,
    vocabulary: Vocabulary,
    key: Option<u64>,
}
#[derive(Default)]
pub(crate) struct Dictionary {
    pub(super) scope: String,
    pub(super) tab: usize,
    query: String,
    filter_people: String,
    index: Arc<Index>,
    managing: bool,
    selected: Selection,
    picked: BTreeSet<String>,
    show_single: bool,
    show_ignored: bool,
    scroll_project: bool,
    jump_to: Option<(String, Instant)>,
    sheet: Option<Sheet>,
    draft: Draft,
    voice_error: Option<String>,
    voice_error_closed: bool,
    hidden_hint: Option<String>,
    pub(crate) voice_opened: bool,
    voice_revision: (usize, usize),
    file_voices: bool,
    legacy_names: Vec<String>,
    pending_voices: Vec<people::Candidate>,
    show_pending: bool,
    preview_voice: Option<String>,
    scroll_reset: usize,
}
enum Sheet {
    NewProject,
    Projects,
    EffectiveTerms,
    Add,
    Edit(usize),
    Correct(Suggestion),
    Move(Selection),
    Delete(Selection),
    Merge(Suggestion),
    Accept(Vec<Suggestion>),
    Ignore(Vec<Suggestion>),
    Voice(people::Operation),
}
#[derive(Default)]
struct Draft {
    name: String,
    aliases: String,
    batch: usize,
    pasted: String,
    selected: Option<String>,
    focus: bool,
    error: String,
    last_added: String,
    audio: Option<std::path::PathBuf>,
    extracting: Option<Receiver<Result<voice::Voices, String>>>,
    tos: voice::Storage,
    editing_storage: bool,
    consent: bool,
    source_link: String,
    source_tab: usize,
}
fn scope_name(scope: &str) -> &str {
    if scope.is_empty() {
        "通用词典"
    } else {
        scope
    }
}
fn button(ui: &mut Ui, r: Rect, key: impl Hash, name: &str, primary: bool, enabled: bool) -> bool {
    let hit = if enabled {
        Some(target(ui, r, key))
    } else {
        None
    };
    if let Some(hit) = hit.as_ref() {
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    }
    let hovered = hit.as_ref().is_some_and(|v| v.hovered());
    let (bg, fg, border) = if !enabled {
        (WHITE, Color32::from_rgb(161, 172, 193), LINE)
    } else if primary {
        (if hovered { ACCENT_HOVER } else { ACCENT }, WHITE, CLEAR)
    } else {
        (
            if hovered { PALE } else { WHITE },
            if hovered { ACCENT } else { INK },
            EDGE,
        )
    };
    tile(ui, r, 7, bg, border);
    center(ui, r.center(), name, 13., true, fg);
    hit.is_some_and(|r| r.clicked())
}
fn tool(ui: &mut Ui, r: Rect, key: impl Hash, symbol: &str, hint: &str, color: Color32) -> bool {
    let hit = target(ui, r, key).on_hover_text(hint);
    if hit.hovered() {
        tile(
            ui,
            r,
            8,
            if color == RED {
                Color32::from_rgb(255, 236, 237)
            } else {
                PALE
            },
            CLEAR,
        );
    }
    icon(ui, r.center(), symbol, 15., color);
    hit.clicked()
}
fn check(ui: &mut Ui, at: Pos2, selected: bool, mixed: bool) {
    let on = selected || mixed;
    tile(
        ui,
        Rect::from_center_size(at, Vec2::splat(16.)),
        5,
        if on { ACCENT } else { WHITE },
        if on { ACCENT } else { EDGE },
    );
    if on {
        icon(
            ui,
            at,
            if mixed { "minus" } else { "checkmark" },
            10.,
            WHITE,
        );
    }
}
fn search(ui: &mut Ui, r: Rect, id: &str, query: &mut String, hint: &str) -> bool {
    let focused = ui.memory(|m| m.has_focus(Id::new(id)));
    tile(ui, r, 9, WHITE, if focused { ACCENT } else { EDGE });
    icon(
        ui,
        r.left_center() + vec2(17., 0.),
        "magnifyingglass",
        14.,
        MUTED,
    );
    let edit = field(
        ui,
        box_at(r.left() + 32., r.top(), r.width() - 63., r.height()),
        id,
        query,
        hint,
    );
    if !query.is_empty()
        && (tool(
            ui,
            Rect::from_center_size(r.right_center() - vec2(16., 0.), Vec2::splat(24.)),
            ("clear", id),
            "xmark.circle.fill",
            "清空搜索",
            MUTED,
        ) || focused && ui.input(|i| i.key_pressed(egui::Key::Escape)))
    {
        query.clear();
        edit.request_focus();
    }
    edit.lost_focus()
        && ui.input(|i| {
            i.key_pressed(egui::Key::Enter)
                && !i.events.iter().any(|e| matches!(e, egui::Event::Ime(_)))
        })
}
fn divider(ui: &Ui, r: Rect, y: f32) {
    line(ui, pos2(r.left(), y), pos2(r.right(), y));
}
fn section(ui: &Ui, r: Rect, title: &str, count: String) {
    line(ui, r.left_top(), r.right_top());
    let name = left(ui, r.left_top() + vec2(16., 26.), title, 15., true, INK);
    left(
        ui,
        pos2(name.right() + 10., name.center().y),
        &count,
        12.5,
        false,
        MUTED,
    );
    divider(ui, r, r.top() + 52.);
}
fn empty(ui: &Ui, r: Rect, symbol: &str, title: &str, detail: &str) {
    let art = match symbol {
        "magnifyingglass" => Art::Lookup,
        "waveform" => Art::Voice,
        _ => Art::Words,
    };
    empty_state(ui, r, art, title, detail);
}

impl Dictionary {
    pub(super) fn refresh(&mut self, c: &Config, notes: &[Note]) {
        // Rebuild only after edits, new minutes or project moves. Never scan full transcripts here.
        let mut h = std::hash::DefaultHasher::new();
        c.words.hash(&mut h);
        c.ignored.hash(&mut h);
        self.scope.hash(&mut h);
        for n in notes {
            n.id.hash(&mut h);
            n.project.hash(&mut h);
            n.candidates.hash(&mut h);
        }
        let key = Some(h.finish());
        if self.index.key == key {
            return;
        }
        self.index = Arc::new(Index {
            key,
            rows: c
                .words
                .keys()
                .map(|s| (s.clone(), vocab::entries(c, s)))
                .collect(),
            boxes: vocab::inboxes(notes, c),
            vocabulary: c.vocabulary(&self.scope),
        });
    }
    pub(super) fn pending(&self) -> usize {
        self.index.boxes.values().map(|v| v.frequent.len()).sum()
    }
    pub(super) fn tabs(&mut self, ui: &mut Ui, r: Rect) {
        tile(ui, r, 9, SUBTLE, CLEAR);
        let width = (r.width() - 6.) / 2.;
        for (idx, (name, glyph)) in [("词典", "book"), ("声纹库", "waveform")]
            .into_iter()
            .enumerate()
        {
            let rect = box_at(
                r.left() + 3. + width * idx as f32,
                r.top() + 3.,
                width,
                r.height() - 6.,
            );
            let hit = target(ui, rect, ("dictionary-tabs", idx));
            hit.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::RadioButton,
                    true,
                    self.tab == idx,
                    name,
                )
            });
            if hit.clicked() {
                self.tab = idx;
            }
            let selected = idx == self.tab;
            let color = if selected { ACCENT } else { MUTED };
            if selected || hit.hovered() {
                tile(
                    ui,
                    rect,
                    7,
                    if selected { PALE } else { HOVER },
                    if selected { TINT } else { CLEAR },
                );
            }
            let half_text = name.chars().count() as f32 * 7.;
            icon(
                ui,
                rect.center() - vec2(half_text + 4., 0.),
                glyph,
                17.,
                color,
            );
            center(
                ui,
                rect.center() + vec2(12., 0.),
                name,
                14.,
                selected,
                color,
            );
        }
    }
    fn switch(&mut self, scope: String) {
        self.scope = scope;
        self.query.clear();
        self.selected.clear();
        self.picked.clear();
        self.show_single = false;
        self.show_ignored = false;
        self.managing = false;
        self.scroll_project = true;
        self.jump_to = None;
        self.scroll_reset += 1;
    }
    fn open(&mut self, sheet: Sheet) {
        self.draft = Draft {
            focus: true,
            ..Default::default()
        };
        match &sheet {
            Sheet::Edit(i) => {
                let e = &self.index.rows[&self.scope][*i];
                self.draft.name = e.name.clone();
                self.draft.aliases = e.aliases.join("、");
            }
            Sheet::Correct(s) => self.draft.name = s.text.clone(),
            Sheet::Add => {
                self.draft.name = self.query.trim().into();
                self.draft.pasted = self.draft.name.clone();
            }
            Sheet::Voice(v) => self.draft.name = v.name().into(),
            _ => {}
        }
        self.sheet = Some(sheet);
    }
    fn update(
        &mut self,
        app: &mut App,
        edit: impl FnOnce(&mut Config, &str) -> Result<()>,
    ) -> Result<()> {
        let mut c = app.config.clone();
        edit(&mut c, &self.scope)?;
        app.preferences.save(&app.invitation.personal_config(&c))?;
        app.config = c;
        self.managing = false;
        self.selected.clear();
        self.picked.clear();
        self.refresh(&app.config, &app.notes);
        Ok(())
    }
    fn highlight(&mut self, word: &str) {
        self.query.clear();
        self.jump_to = Some((word.into(), Instant::now()));
        self.scroll_reset += 1;
    }
    fn quick_add(&mut self, app: &mut App, e: Entry, source: Option<&Suggestion>) {
        let name = e.name.clone();
        let result = self.update(app, |c, scope| {
            let mut rows = vocab::entries(c, scope);
            vocab::add(&mut rows, vec![e], false)?;
            vocab::store(c, scope, &rows);
            Ok(())
        });
        match result {
            Ok(()) => self.highlight(&name),
            Err(e) => {
                self.open(source.cloned().map(Sheet::Correct).unwrap_or(Sheet::Add));
                self.draft.error = e.to_string();
            }
        }
    }
    pub(super) fn show(&mut self, app: &mut App, ui: &mut Ui, r: Rect) {
        let margin: f32 = if r.width() < 850. { 18. } else { 32. };
        let r = r.shrink2(vec2(margin.max((r.width() - 1440.) * 0.5), 16.));
        if self.tab == 1 {
            self.people(app, ui, r);
        } else {
            self.voice_opened = false;
            let old_scope = self.scope.clone();
            self.projects(app, ui, r);
            if old_scope != self.scope {
                self.refresh(&app.config, &app.notes);
            }
            let index = self.index.clone();
            let rows = index
                .rows
                .get(&self.scope)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let empty_box = Inbox::default();
            let inbox = index.boxes.get(&self.scope).unwrap_or(&empty_box);
            let gap = if r.width() < 850. { 14. } else { 24. };
            let side = ((r.width() - gap) * 0.4).max(307.);
            let top = r.top() + 94.;
            let left = Rect::from_min_max(
                pos2(r.left(), top),
                pos2(r.right() - gap - side, r.bottom()),
            );
            let right = Rect::from_min_max(pos2(r.right() - side, top), r.max);
            self.words(app, ui, left, rows);
            self.harvest(app, ui, right, inbox, !rows.is_empty());
        }
        self.modal(app, ui.ctx());
    }
    fn projects(&mut self, app: &App, ui: &mut Ui, r: Rect) {
        let projects = app.projects();
        let at = r.top();
        self.project(ui, box_at(r.left(), at, 123., 35.), "");
        let edge = r.left() + 136.;
        line(ui, pos2(edge, at + 7.), pos2(edge, at + 28.));
        let mut list = child(
            ui,
            box_at(edge + 12., at, r.right() - edge - 174., 38.),
            "scopes",
        );
        if projects.is_empty() {
            left(
                &list,
                list.max_rect().left_center(),
                "暂无项目",
                13.,
                false,
                MUTED,
            );
        } else {
            egui::ScrollArea::horizontal()
                .id_salt("project-tabs")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(&mut list, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        for p in projects {
                            let w = ui
                                .painter()
                                .layout_no_wrap(p.clone(), font(13.5, true), INK)
                                .size()
                                .x;
                            let (rect, _) = ui.allocate_exact_size(
                                vec2(w.min(145.) + 77., 35.),
                                egui::Sense::hover(),
                            );
                            if self.scroll_project && p == self.scope {
                                ui.scroll_to_rect(rect, Some(Align::Center));
                            }
                            self.project(ui, rect, &p);
                        }
                    });
                });
            if tool(
                ui,
                box_at(r.right() - 148., at, 32., 34.),
                "browse-scopes",
                "list.bullet",
                "查找项目",
                MUTED,
            ) {
                self.open(Sheet::Projects);
            }
        }
        self.scroll_project = false;
        if button(
            ui,
            box_at(r.right() - 107., at + 1., 107., 33.),
            "new-scope",
            "＋  新建项目",
            false,
            true,
        ) {
            self.open(Sheet::NewProject);
        }
        if self.index.vocabulary.rows.is_empty() {
            left(
                ui,
                pos2(r.left() + 4., at + 57.),
                "词条和别名用于转写、纪要和会议助手",
                13.,
                false,
                MUTED,
            );
            return;
        }
        let preview = box_at(r.left(), at + 44., 108., 29.);
        let hit = target(ui, preview, "effective-terms");
        tile(
            ui,
            preview,
            8,
            PALE,
            if hit.hovered() { TINT } else { CLEAR },
        );
        icon(
            ui,
            preview.left_center() + vec2(16., 0.),
            "book",
            14.,
            ACCENT,
        );
        left(
            ui,
            preview.left_center() + vec2(30., 0.),
            "生效词表",
            12.5,
            true,
            ACCENT,
        );
        icon(
            ui,
            preview.right_center() - vec2(13., 0.),
            "chevron.right",
            10.,
            ACCENT,
        );
        if hit.clicked() {
            self.open(Sheet::EffectiveTerms);
        }
        let v = &self.index.vocabulary;
        let scope = if self.scope.is_empty() {
            ""
        } else {
            "项目优先，含通用词条　"
        };
        let summary = format!(
            "{scope}{} 个词条、{} 个别名　·　实时转写、录音导入、纪要和助手共用",
            v.rows.len(),
            v.alias_count
        );
        clipped(
            ui,
            box_at(
                preview.right() + 12.,
                preview.top(),
                r.width() - 120.,
                preview.height(),
            ),
            &summary,
            12.5,
            false,
            MUTED,
        );
    }
    fn project(&mut self, ui: &mut Ui, r: Rect, key: &str) {
        let on = self.scope == key;
        let hit = target(ui, r, ("scope", key)).on_hover_text(scope_name(key));
        if on || hit.hovered() {
            tile(ui, r, 17, if on { PALE } else { WHITE }, CLEAR);
        }
        let color = if on { ACCENT } else { MUTED };
        icon(
            ui,
            r.left_center() + vec2(19., 0.),
            if key.is_empty() {
                "globe"
            } else if on {
                "folder.fill"
            } else {
                "folder"
            },
            14.,
            color,
        );
        clipped(
            ui,
            box_at(r.left() + 32., r.top(), r.width() - 62., 35.),
            scope_name(key),
            13.,
            true,
            color,
        );
        let count = self.index.rows.get(key).map_or(0, Vec::len);
        if count > 0 {
            center(
                ui,
                r.right_center() - vec2(20., 0.),
                &count.to_string(),
                11.5,
                true,
                color,
            );
        }
        if self
            .index
            .boxes
            .get(key)
            .is_some_and(|b| !b.frequent.is_empty())
        {
            ui.painter()
                .circle_filled(r.right_center() + vec2(-7., -7.), 3., ACCENT);
        }
        if hit.clicked() && !on {
            self.switch(key.into());
        }
    }
    fn words(&mut self, app: &mut App, ui: &mut Ui, r: Rect, rows: &[Entry]) {
        section(
            ui,
            r,
            if self.scope.is_empty() {
                "通用词条"
            } else {
                "项目词条"
            },
            format!("{} 个", rows.len()),
        );
        let x = r.left() + 15.;
        let end = r.right() - 15.;
        let mode = box_at(end - 91., r.top() + 10., 91., 32.);
        if !rows.is_empty() {
            let hit = target(ui, mode, "manage");
            if hit.hovered() {
                tile(ui, mode, 9, PALE, CLEAR);
            }
            icon(
                ui,
                mode.left_center() + vec2(15., 0.),
                if self.managing {
                    "checkmark"
                } else {
                    "checklist"
                },
                15.,
                ACCENT,
            );
            left(
                ui,
                mode.left_center() + vec2(32., 0.),
                if self.managing {
                    "完成"
                } else {
                    "批量管理"
                },
                13.,
                true,
                ACCENT,
            );
            if hit.clicked() {
                self.managing = !self.managing;
                self.selected.clear();
            }
        }
        let y = r.top() + 63.;
        let key = self.query.trim().to_lowercase();
        let mut visible: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, e)| e.matches(&key))
            .collect();
        if self.managing {
            let all = !visible.is_empty() && visible.len() == self.selected.len();
            let select = box_at(x, y, 142., 34.);
            check(
                ui,
                select.left_center() + vec2(9., 0.),
                all,
                !all && !self.selected.is_empty(),
            );
            left(
                ui,
                select.left_center() + vec2(27., 0.),
                &format!("已选择 {} 个词", self.selected.len()),
                13.,
                true,
                INK,
            );
            if target(ui, select, "all-words").clicked() {
                self.selected = if all {
                    Selection::new()
                } else {
                    visible.iter().map(|(i, _)| *i).collect()
                };
            }
            if button(
                ui,
                box_at(end - 150., y, 82., 34.),
                "move-all",
                "移动到",
                false,
                !self.selected.is_empty(),
            ) {
                self.open(Sheet::Move(self.selected.clone()));
            }
            if button(
                ui,
                box_at(end - 60., y, 60., 34.),
                "del-all",
                "删除",
                false,
                !self.selected.is_empty(),
            ) {
                self.open(Sheet::Delete(self.selected.clone()));
            }
        } else {
            if self.sheet.is_none()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F))
            {
                ui.memory_mut(|m| m.request_focus(Id::new("lookup")));
            }
            let enter = search(
                ui,
                box_at(x, y, end - x - 110., 34.),
                "lookup",
                &mut self.query,
                "搜索词条或别名",
            );
            if self.query.trim().to_lowercase() != key {
                let q = self.query.trim().to_lowercase();
                visible = rows
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.matches(&q))
                    .collect();
                self.scroll_reset += 1;
            }
            if button(
                ui,
                box_at(end - 100., y, 100., 34.),
                "add-entry",
                "＋ 添加词条",
                true,
                true,
            ) {
                self.open(Sheet::Add);
            }
            if enter && !self.query.trim().is_empty() && visible.is_empty() {
                self.quick_add(app, Entry::new(&self.query, ""), None);
            }
        }
        divider(ui, r, r.top() + 108.);
        let body = box_at(
            r.left() + 1.,
            r.top() + 109.,
            r.width() - 2.,
            r.height() - 119.,
        );
        if visible.is_empty() {
            let no_query = self.query.trim().is_empty();
            let at = body.center();
            empty(
                ui,
                body.translate(vec2(0., -46.)),
                if no_query {
                    "character.book.closed"
                } else {
                    "magnifyingglass"
                },
                if no_query {
                    "添加第一个词条"
                } else {
                    "没有找到匹配的词条"
                },
                if no_query {
                    "添加人名和术语，转写时优先识别"
                } else {
                    "按回车添加，也可以先编辑再保存"
                },
            );
            if !no_query {
                if button(
                    ui,
                    box_at(at.x - 103., at.y + 31., 102., 34.),
                    "prefill",
                    "编辑后添加",
                    false,
                    true,
                ) {
                    self.open(Sheet::Add);
                }
                if button(
                    ui,
                    box_at(at.x + 9., at.y + 31., 94., 34.),
                    "quick",
                    "直接添加",
                    true,
                    true,
                ) {
                    self.quick_add(app, Entry::new(&self.query, ""), None);
                }
            }
            return;
        }
        let mut body = child(ui, body, "entries");
        body.spacing_mut().item_spacing.y = 0.;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("entries", self.scroll_reset))
            .auto_shrink([false, false]);
        if let Some((name, ts)) = &self.jump_to {
            if ts.elapsed().as_millis() < 150 {
                if let Some(at) = visible.iter().position(|(_, e)| &e.name == name) {
                    scroll = scroll.vertical_scroll_offset(at as f32 * 47.);
                }
            }
        }
        scroll.show_rows(&mut body, 47., visible.len(), |ui, range| {
            for pos in range {
                let (idx, e) = visible[pos];
                let (row, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 47.), egui::Sense::hover());
                let hover = ui.rect_contains_pointer(row);
                let active = self.selected.contains(&idx)
                    || self
                        .jump_to
                        .as_ref()
                        .is_some_and(|(v, t)| v == &e.name && t.elapsed().as_secs() < 2);
                if hover || active {
                    tile(ui, row, 0, if active { PALE } else { FAINT }, CLEAR);
                }
                let tools = if self.managing || !hover { 0. } else { 97. };
                let hit = target(
                    ui,
                    box_at(row.left(), row.top(), row.width() - tools, 47.),
                    ("entry", idx),
                )
                .on_hover_text(e.line());
                if hit.clicked() {
                    if self.managing {
                        if !self.selected.insert(idx) {
                            self.selected.remove(&idx);
                        }
                    } else {
                        self.open(Sheet::Edit(idx));
                    }
                }
                let mut tx = x;
                if self.managing {
                    check(
                        ui,
                        pos2(x + 9., row.center().y),
                        self.selected.contains(&idx),
                        false,
                    );
                    tx += 28.;
                }
                let free = row.right() - tx - tools - 10.;
                let name = ui
                    .painter()
                    .layout_no_wrap(e.name.clone(), font(14., true), INK)
                    .size()
                    .x
                    .min(if e.aliases.is_empty() {
                        free
                    } else {
                        free * 0.56
                    });
                clipped(
                    ui,
                    box_at(tx, row.top(), name + 2., 47.),
                    &e.name,
                    14.,
                    true,
                    INK,
                );
                if !e.aliases.is_empty() {
                    clipped(
                        ui,
                        box_at(tx + name + 12., row.top(), free - name - 12., 47.),
                        &e.aliases.join("、"),
                        13.,
                        false,
                        MUTED,
                    );
                }
                if !self.managing && hover {
                    let x = row.right() - 98.;
                    if tool(
                        ui,
                        box_at(x, row.top() + 9., 29., 29.),
                        ("move", idx),
                        "folder",
                        "移动到其他词典",
                        MUTED,
                    ) {
                        self.open(Sheet::Move(Selection::from([idx])));
                    }
                    if tool(
                        ui,
                        box_at(x + 30., row.top() + 9., 29., 29.),
                        ("edit", idx),
                        "pencil",
                        "编辑词条",
                        MUTED,
                    ) {
                        self.open(Sheet::Edit(idx));
                    }
                    if tool(
                        ui,
                        box_at(x + 60., row.top() + 9., 29., 29.),
                        ("delete", idx),
                        "trash",
                        "删除词条",
                        if hover { RED } else { MUTED },
                    ) {
                        self.open(Sheet::Delete(Selection::from([idx])));
                    }
                }
                divider(ui, row, row.bottom());
            }
        });
    }
    fn harvest(&mut self, app: &mut App, ui: &mut Ui, r: Rect, inbox: &Inbox, can_merge: bool) {
        let total = inbox.frequent.len() + inbox.single.len();
        section(
            ui,
            r,
            "候选词",
            if total > 0 {
                format!("{total} 个")
            } else {
                String::new()
            },
        );
        if total > 0
            && button(
                ui,
                box_at(r.right() - 98., r.top() + 11., 83., 30.),
                "ignore-all",
                "全部忽略",
                false,
                total > 0,
            )
        {
            self.open(Sheet::Ignore(
                inbox
                    .frequent
                    .iter()
                    .chain(&inbox.single)
                    .cloned()
                    .collect(),
            ));
        }
        let mut y = r.top() + 53.;
        if total == 0 && inbox.ignored.is_empty() {
            let body = Rect::from_min_max(pos2(r.left(), y), r.max);
            empty_state(
                ui,
                body,
                Art::Inbox,
                "暂无待确认的新词",
                "会中发现的新词会收集在这里",
            );
            return;
        }
        let visible: Vec<_> = inbox
            .frequent
            .iter()
            .chain(inbox.single.iter().filter(|_| self.show_single))
            .collect();
        if !visible.is_empty() {
            let selected: Vec<_> = visible
                .iter()
                .filter(|s| self.picked.contains(&s.key()))
                .copied()
                .collect();
            let all = visible.len() == selected.len();
            let select = box_at(r.left() + 15., y + 10., 95., 34.);
            check(
                ui,
                select.left_center() + vec2(9., 0.),
                all,
                !all && !selected.is_empty(),
            );
            left(
                ui,
                select.left_center() + vec2(27., 0.),
                "全选",
                13.,
                true,
                INK,
            );
            if target(ui, select, "pick-all").clicked() {
                self.picked = if all {
                    BTreeSet::new()
                } else {
                    visible.iter().map(|s| s.key()).collect()
                };
            }
            if button(
                ui,
                box_at(r.right() - 146., y + 10., 131., 34.),
                "accept-many",
                &format!("采纳所选 {} 个", selected.len()),
                true,
                !selected.is_empty(),
            ) {
                self.open(Sheet::Accept(selected.into_iter().cloned().collect()));
            }
            y += 55.;
            divider(ui, r, y);
        }
        let mut body = child(
            ui,
            box_at(r.left() + 1., y + 1., r.width() - 2., r.bottom() - y - 10.),
            "harvest",
        );
        body.spacing_mut().item_spacing.y = 0.;
        egui::ScrollArea::vertical()
            .id_salt(("inbox", &self.scope))
            .auto_shrink([false, false])
            .show(&mut body, |ui| {
                for (group, items, name) in [
                    (0, &inbox.frequent, "值得处理"),
                    (1, &inbox.single, "只出现过一场"),
                    (2, &inbox.ignored, "已忽略"),
                ] {
                    if items.is_empty() {
                        continue;
                    }
                    let (head, _) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 38.), egui::Sense::hover());
                    let expanded = match group {
                        1 => self.show_single,
                        2 => self.show_ignored,
                        _ => true,
                    };
                    if group != 0 {
                        let hit = target(ui, head, ("fold", group));
                        if hit.clicked() {
                            if group == 1 {
                                self.show_single = !self.show_single;
                                self.picked
                                    .retain(|k| inbox.frequent.iter().any(|s| s.key() == *k));
                            } else {
                                self.show_ignored = !self.show_ignored;
                            }
                        }
                        icon(
                            ui,
                            head.right_center() - vec2(22., 0.),
                            if expanded {
                                "chevron.down"
                            } else {
                                "chevron.right"
                            },
                            11.,
                            MUTED,
                        );
                    }
                    left(
                        ui,
                        head.left_center() + vec2(16., 0.),
                        &format!("{name}   {}", items.len()),
                        12.5,
                        true,
                        MUTED,
                    );
                    if !expanded {
                        continue;
                    }
                    for s in items {
                        let ignored = group == 2;
                        let variants = s.forms.len() > 1 || s.forms.first() != Some(&s.text);
                        let extra = if variants { 24. } else { 0. };
                        let height = if ignored { 72. } else { 106. } + extra;
                        let (row, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), height),
                            egui::Sense::hover(),
                        );
                        if !ui.is_rect_visible(row) {
                            continue;
                        }
                        let x = row.left() + 15.;
                        let y = row.top();
                        let end = row.right() - 14.;
                        let key = s.key();
                        let name = box_at(x, y, end - x - 93., 34.);
                        if !ignored {
                            check(ui, pos2(x + 9., y + 17.), self.picked.contains(&key), false);
                            if target(ui, name, ("pick", &key))
                                .on_hover_text(&s.text)
                                .clicked()
                                && !self.picked.insert(key.clone())
                            {
                                self.picked.remove(&key);
                            }
                        }
                        let pad = if ignored { 0. } else { 27. };
                        clipped(
                            ui,
                            box_at(x + pad, y, name.width() - pad, 34.),
                            &s.text,
                            14.5,
                            true,
                            INK,
                        );
                        if ignored {
                            if button(
                                ui,
                                box_at(end - 65., y + 4., 65., 28.),
                                ("restore", &key),
                                "恢复",
                                false,
                                true,
                            ) {
                                if let Err(e) = self.update(app, |c, scope| {
                                    if let Some(set) = c.ignored.get_mut(scope) {
                                        for k in &s.spellings {
                                            set.remove(k);
                                        }
                                    }
                                    Ok(())
                                }) {
                                    app.status = e.to_string();
                                }
                            }
                        } else {
                            text(
                                ui,
                                pos2(end, y + 17.),
                                Align2::RIGHT_CENTER,
                                &format!("{} 次 · {} 场", s.count, s.meetings),
                                12.,
                                false,
                                MUTED,
                            );
                        }
                        if variants {
                            let forms = format!("转写里写作  {}", s.forms.join("、"));
                            let bounds = box_at(x, y + 33., end - x, 21.);
                            clipped(ui, bounds, &forms, 12., false, MUTED);
                            ui.interact(bounds, Id::new(("forms", &key)), egui::Sense::hover())
                                .on_hover_text(forms);
                        }
                        let n = &app.notes[s.latest];
                        let source = box_at(x, y + 34. + extra, end - x, 25.);
                        let hit = target(ui, source, ("source", &key))
                            .on_hover_text(format!("查看「{}」的完整转写", n.title));
                        icon(
                            ui,
                            source.left_center() + vec2(7., 0.),
                            "waveform",
                            13.,
                            ACCENT,
                        );
                        clipped(
                            ui,
                            box_at(x + 20., source.top(), source.width() - 89., 25.),
                            &n.title,
                            12.5,
                            false,
                            if hit.hovered() { ACCENT } else { MUTED },
                        );
                        text(
                            ui,
                            source.right_center(),
                            Align2::RIGHT_CENTER,
                            &stamp(s.seconds as f64),
                            12.,
                            true,
                            ACCENT,
                        );
                        if hit.clicked() {
                            app.open(s.latest);
                            app.tab = 1;
                            app.ui_state.chat.jump = Some(s.line.clone());
                            return;
                        }
                        if !ignored {
                            let y = y + 65. + extra;
                            let actions = [
                                ("修改后添加", 88.),
                                ("直接添加", 70.),
                                ("并入", 45.),
                                ("忽略", 45.),
                            ];
                            let mut at = x;
                            for (i, (title, w)) in actions.iter().enumerate() {
                                if i == 2 && !can_merge {
                                    continue;
                                }
                                let area = box_at(at, y, *w, 30.);
                                let hit = target(ui, area, ("inbox-action", &key, i));
                                if i == 0 || hit.hovered() {
                                    tile(ui, area, 8, PALE, CLEAR);
                                }
                                center(
                                    ui,
                                    area.center(),
                                    title,
                                    12.5,
                                    true,
                                    if i == 3 { MUTED } else { ACCENT },
                                );
                                if hit.clicked() {
                                    match i {
                                        0 => self.open(Sheet::Correct(s.clone())),
                                        1 => self.quick_add(app, Entry::new(&s.text, ""), Some(s)),
                                        2 => self.open(Sheet::Merge(s.clone())),
                                        _ => {
                                            if let Err(e) = self.update(app, |c, scope| {
                                                c.ignored
                                                    .entry(scope.into())
                                                    .or_default()
                                                    .extend(s.spellings.clone());
                                                Ok(())
                                            }) {
                                                app.status = e.to_string();
                                            }
                                        }
                                    }
                                }
                                at += w + 5.;
                            }
                        }
                        divider(ui, row, row.bottom());
                    }
                }
            });
    }
}
