use super::*;
use crate::minutes::document::{outline, Chapter, Kind, Paragraph};

fn rule(ui: &mut Ui) {
    ui.add_space(9.);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), egui::Sense::hover());
    line(ui, r.left_center(), r.right_center());
    ui.add_space(10.);
}
fn heading(ui: &mut Ui, symbol: &str, title: &str, extra: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(20., 26.), egui::Sense::hover());
        icon(ui, r.center(), symbol, 18., ACCENT);
        ui.label(label(title, 16., true, INK));
        if !extra.is_empty() {
            ui.label(label(extra, 12., false, MUTED));
        }
    });
}

// The outline stays alongside the document when there is space. The same
// rows and targets are also used by the compact menu.
fn directory(
    ui: &mut Ui,
    chapters: &[Chapter],
    tasks: usize,
    frames: usize,
    active: usize,
    compact: bool,
) -> Option<usize> {
    let mut jump = None;
    let mut number = 0;
    ui.spacing_mut().item_spacing.y = 2.;
    let mut row = |i: usize, name: &str, icon_name: &str, detail: &str| {
        let (r, hit) =
            ui.allocate_exact_size(vec2(ui.available_width(), 34.), egui::Sense::click());
        let selected = active == i;
        let color = if selected { ACCENT } else { MUTED };
        if selected || hit.hovered() {
            tile(ui, r, 7, if selected { PALE } else { SUBTLE }, CLEAR);
        }
        let at = r.left_center() + vec2(18., 0.);
        if icon_name.is_empty() {
            number += 1;
            center(ui, at, &format!("{number:02}"), 12., selected, color);
        } else {
            icon(ui, at, icon_name, 14., color);
        }
        let w = if detail.is_empty() {
            6.
        } else {
            (detail.len() as f32 * 7.) + 15.
        };
        clipped(
            ui,
            box_at(r.left() + 34., r.top(), r.width() - 34. - w, r.height()),
            name,
            13.,
            selected,
            if selected { color } else { INK },
        );
        text(
            ui,
            r.right_center() - vec2(8., 0.),
            Align2::RIGHT_CENTER,
            detail,
            11.5,
            false,
            color,
        );
        if hit
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(name)
            .clicked()
        {
            jump = Some(i);
            if compact {
                ui.close_menu();
            }
        }
    };
    for (i, c) in chapters.iter().enumerate() {
        let icon = match c.kind {
            Kind::Topic => "",
            Kind::Overview => "text.alignleft",
            Kind::Pending => "bubble.left.and.bubble.right",
            Kind::Appendix => "doc.text",
        };
        let time = if c.kind == Kind::Topic {
            c.paragraphs
                .iter()
                .filter_map(|p| p.source)
                .map(|l| l.start)
                .min_by(f64::total_cmp)
                .map(|t| {
                    let s = stamp(t);
                    s.strip_prefix("00:").unwrap_or(&s).to_owned()
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        row(i, c.title, icon, &time);
    }
    if tasks > 0 {
        row(
            chapters.len(),
            "行动项",
            "checkmark.circle",
            &tasks.to_string(),
        );
    }
    if frames > 0 {
        row(
            chapters.len() + 1,
            "会议画面",
            "photo.on.rectangle",
            &frames.to_string(),
        );
    }
    jump
}

fn navigation(
    ui: &mut Ui,
    side: Option<&mut Ui>,
    chapters: &[Chapter],
    tasks: usize,
    frames: usize,
    active: usize,
) -> Option<usize> {
    if let Some(side) = side {
        side.add_space(18.);
        side.label(label("章节目录", 14., true, INK));
        side.add_space(10.);
        return egui::ScrollArea::vertical()
            .id_salt("chapters")
            .show(side, |ui| {
                ui.set_width(ui.available_width() - 8.);
                directory(ui, chapters, tasks, frames, active, false)
            })
            .inner;
    }
    let count = chapters.iter().filter(|c| c.kind == Kind::Topic).count();
    if chapters.is_empty() || (count < 2 && tasks == 0 && chapters.len() == 1) {
        return None;
    }
    let mut jump = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 12.;
        ui.menu_button(label("章节目录", 13., true, INK), |ui| {
            ui.set_width(254.);
            jump = egui::ScrollArea::vertical()
                .max_height(330.)
                .show(ui, |ui| {
                    directory(ui, chapters, tasks, frames, active, true)
                })
                .inner;
        });
        if count > 0 {
            ui.label(label(&format!("{count} 个章节"), 12., false, MUTED));
        }
        if tasks > 0
            && ui
                .add(
                    Button::new(label(&format!("行动项  {tasks}"), 13., false, ACCENT))
                        .frame(false),
                )
                .clicked()
        {
            jump = Some(chapters.len());
        }
        if frames > 0
            && ui
                .add(
                    Button::new(label(&format!("会议画面  {frames}"), 13., false, ACCENT))
                        .frame(false),
                )
                .clicked()
        {
            jump = Some(chapters.len() + 1);
        }
    });
    ui.add_space(9.);
    jump
}

fn chapter_title(ui: &mut Ui, c: &Chapter, num: usize, jump: bool) -> bool {
    let id = ui.id().with(("fold", c.title));
    let mut open = jump
        || ui
            .data(|d| d.get_temp::<bool>(id))
            .unwrap_or(c.kind != Kind::Appendix);
    let header = ui
        .horizontal_top(|ui| {
            let (badge, _) = ui.allocate_exact_size(vec2(29., 26.), egui::Sense::hover());
            tile(ui, badge, 7, PALE, CLEAR);
            match c.kind {
                Kind::Topic => center(ui, badge.center(), &format!("{num:02}"), 13., true, ACCENT),
                Kind::Pending => icon(
                    ui,
                    badge.center(),
                    "bubble.left.and.bubble.right",
                    16.,
                    ACCENT,
                ),
                _ => icon(ui, badge.center(), "doc.text", 16., ACCENT),
            }
            let max = ui.available_width();
            ui.vertical(|ui| {
                ui.set_width((max - 34.).max(50.));
                ui.add(
                    egui::Label::new(label(c.title, 17., true, INK).line_height(Some(26.)))
                        .wrap()
                        .selectable(false),
                );
            });
        })
        .response;
    let r = Rect::from_min_size(
        header.rect.min,
        vec2(ui.available_width(), header.rect.height()),
    );
    let hit = target(ui, r, ("title", c.title));
    icon(
        ui,
        pos2(r.right() - 13., r.top() + 13.),
        if open {
            "chevron.down"
        } else {
            "chevron.right"
        },
        15.,
        if hit.hovered() { ACCENT } else { MUTED },
    );
    if hit.clicked() {
        open = !open;
    }
    if hit.clicked() || jump {
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    open
}

fn paragraph(
    ui: &mut Ui,
    para: &Paragraph,
    title: &str,
    photos: &[Photo],
    gallery: &mut Gallery,
    state: &mut State,
    tab: &mut usize,
) {
    let p = para.point;
    let lead = p.after.is_some() || para.image.is_some();
    let prose = |ui: &mut Ui, body: &str, bold: bool, color: Color32| {
        ui.add(
            egui::Label::new(label(body, 15., bold, color).line_height(Some(24.)))
                .wrap()
                .selectable(true),
        )
    };
    let mut response = prose(ui, &p.text, lead, INK);
    if let Some(i) = para.image {
        let w = ui.available_width().min(470.);
        ui.add_space(5.);
        gallery.thumbnail(ui, photos, i, w);
        ui.horizontal_wrapped(|ui| {
            if !para
                .source
                .is_some_and(|l| l.start as u64 == photos[i].time as u64)
            {
                ui.label(label(&stamp(photos[i].time), 12., false, MUTED));
            } else {
                let (r, _) = ui.allocate_exact_size(vec2(14., 18.), egui::Sense::hover());
                icon(ui, r.center(), "photo.on.rectangle", 13., MUTED);
            }
            ui.label(label(
                p.caption
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("会议画面"),
                12.5,
                false,
                MUTED,
            ));
        });
        ui.add_space(3.);
    }
    if let Some(detail) = p.after.as_deref().filter(|s| !s.is_empty()) {
        let details = prose(ui, detail, false, Color32::from_rgb(63, 78, 100));
        response = response.union(details);
    }
    response.context_menu(|ui| {
        let content = || match &p.after {
            Some(after) => format!("{}\n{after}", p.text),
            None => p.text.clone(),
        };
        if ui.button("引用并提问").clicked() {
            state.chat.quote = Some(format!("会议纪要 · {}", content()));
            state.chat.focus = true;
            state.assistant = true;
            ui.close_menu();
        }
        if ui.button("复制段落").clicked() {
            ui.ctx().copy_text(content());
            ui.close_menu();
        }
    });
    if para.source.is_some() || p.tags.iter().any(|s| s != title) {
        ui.horizontal_wrapped(|ui| {
            if let Some(source) = para.source {
                let (r, hit) = ui.allocate_exact_size(vec2(89., 23.), egui::Sense::click());
                let hit = hit
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("定位到完整转写");
                tile(ui, r, 6, if hit.hovered() { TINT } else { PALE }, CLEAR);
                icon(ui, r.left_center() + vec2(13., 0.), "waveform", 13., ACCENT);
                left(
                    ui,
                    r.left_center() + vec2(24., 0.),
                    &stamp(source.start),
                    12.,
                    false,
                    ACCENT,
                );
                if hit.clicked() {
                    *tab = 1;
                    state.chat.jump = Some(source.id.clone());
                }
            }
            for tag in p.tags.iter().filter(|s| *s != title) {
                Frame::new()
                    .fill(SUBTLE)
                    .inner_margin(Margin::symmetric(7, 3))
                    .corner_radius(5)
                    .show(ui, |ui| {
                        ui.label(label(tag, 12., false, MUTED));
                    });
            }
        });
    }
}
fn jump_here(ui: &mut Ui) {
    ui.scroll_to_rect(
        Rect::from_min_size(ui.next_widget_position(), vec2(1., 1.)).expand(6.),
        Some(Align::Min),
    );
}
impl App {
    pub(super) fn minutes_document(&mut self, ui: &mut Ui, i: usize, side: Option<&mut Ui>) {
        let n = &mut self.notes[i];
        let doc = outline(&n.points, &n.lines, &n.photos, &n.tasks);
        ui.set_width((ui.available_width() - 7.).max(130.));
        ui.spacing_mut().item_spacing.y = 5.;
        let key = Id::new(("reading", &n.id));
        let active = ui.data(|d| d.get_temp::<usize>(key)).unwrap_or(0);
        let jump = navigation(
            ui,
            side,
            &doc.chapters,
            n.tasks.len(),
            n.photos.len(),
            active,
        );
        let mut reading = 0;
        let threshold = ui.clip_rect().top() + 60.;
        let mut num = 0;
        let actions = doc.chapters.len();
        let mut body = false;
        for (idx, c) in doc.chapters.iter().enumerate() {
            if c.kind == Kind::Topic {
                num += 1;
            }
            if body {
                rule(ui);
            }
            if ui.next_widget_position().y <= threshold {
                reading = idx;
            }
            if jump == Some(idx) {
                jump_here(ui);
            }
            let overview = c.kind == Kind::Overview;
            if !overview && !chapter_title(ui, c, num, jump == Some(idx)) {
                body = true;
                continue;
            }
            let margin = if overview {
                Margin::symmetric(16, 13)
            } else {
                Margin {
                    left: if ui.available_width() > 460. { 37 } else { 0 },
                    top: 4,
                    ..Default::default()
                }
            };
            Frame::new()
                .inner_margin(margin)
                .corner_radius(11)
                .fill(if overview {
                    Color32::from_rgb(241, 246, 255)
                } else {
                    CLEAR
                })
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if overview {
                        heading(ui, "text.alignleft", "会议概览", "");
                        ui.add_space(1.);
                    }
                    for (p, para) in c.paragraphs.iter().enumerate() {
                        if p != 0 {
                            ui.add_space(if overview { 4. } else { 10. });
                        }
                        ui.push_id(&para.point.id, |ui| {
                            paragraph(
                                ui,
                                para,
                                c.title,
                                &n.photos,
                                &mut self.images,
                                &mut self.ui_state,
                                &mut self.tab,
                            );
                        });
                    }
                });
            if overview {
                ui.add_space(12.);
            }
            body = !overview;
        }
        if !n.tasks.is_empty() {
            if body {
                rule(ui);
            }
            if ui.next_widget_position().y <= threshold {
                reading = actions;
            }
            if jump == Some(actions) {
                jump_here(ui);
            }
            let done = n.tasks.iter().filter(|t| t.done).count();
            heading(
                ui,
                "checkmark.circle",
                "行动项",
                &format!("已完成 {done} / {}", n.tasks.len()),
            );
            for t in &mut n.tasks {
                ui.add_space(4.);
                let text = label(&t.text, 14.5, false, if t.done { MUTED } else { INK })
                    .line_height(Some(22.));
                let text = if t.done { text.strikethrough() } else { text };
                self.dirty |= checkbox(ui, &mut t.done, text).changed();
                if t.owner.is_some() || t.deadline.is_some() {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(16.);
                        if let Some(owner) = &t.owner {
                            ui.label(label(owner, 12.5, true, MUTED));
                        }
                        if let Some(time) = &t.deadline {
                            ui.label(label(time, 12.5, false, MUTED));
                        }
                    });
                }
            }
            body = true;
        }
        if jump == Some(actions + 1) {
            self.tab = 4;
        }
        if !doc.remaining.is_empty() {
            if body {
                rule(ui);
            }
            ui.horizontal(|ui| {
                heading(ui, "photo.on.rectangle", "更多画面", "");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .link(label(
                            &format!("查看全部 {} 张", n.photos.len()),
                            13.,
                            false,
                            ACCENT,
                        ))
                        .clicked()
                    {
                        self.tab = 4;
                    }
                });
            });
            ui.add_space(4.);
            self.images.grid(ui, &n.photos, &doc.remaining, true);
        }
        if reading != active {
            ui.data_mut(|d| d.insert_temp(key, reading));
            ui.ctx().request_repaint();
        }
        ui.add_space(45.);
    }
}
