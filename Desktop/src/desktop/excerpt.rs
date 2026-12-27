use super::*;

const LINE_HEIGHT: f32 = 21.;
const TEXT_HEIGHT: f32 = 6. * LINE_HEIGHT;
const MAX_HEIGHT: f32 = TEXT_HEIGHT + 98.;

pub(crate) struct Excerpt {
    badge: Id,
    pub(super) line: String,
    // Refreshed only by a visible badge, so scrolling away also ends the clip.
    anchor: Option<Rect>,
    autoplay: bool,
    group: Vec<String>,
    pub(super) error: Option<String>,
}

pub(super) fn badge(ui: &mut Ui, source: &Line, state: &mut State, tab: &mut usize) {
    let (r, hit) = ui.allocate_exact_size(vec2(89., 23.), egui::Sense::click());
    if !ui.is_rect_visible(r) {
        return;
    }
    let id = ui.id().with(&source.id);
    let current = state.excerpt.as_mut().filter(|e| e.badge == id);
    let active = current.is_some();
    let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
    tile(
        ui,
        r,
        6,
        if active {
            ACCENT
        } else if hit.hovered() {
            TINT
        } else {
            PALE
        },
        CLEAR,
    );
    let color = if active { WHITE } else { ACCENT };
    icon(ui, r.left_center() + vec2(13., 0.), "waveform", 13., color);
    left(
        ui,
        r.left_center() + vec2(24., 0.),
        &stamp(source.start),
        12.,
        false,
        color,
    );
    if hit.secondary_clicked() {
        *tab = 1;
        state.chat.jump = Some(source.id.clone());
        ui.ctx().request_repaint();
    } else if let Some(current) = current {
        current.anchor = (!hit.clicked()).then_some(r);
    } else if hit.clicked() {
        state.excerpt = Some(Excerpt {
            badge: id,
            line: source.id.clone(),
            anchor: Some(r),
            autoplay: true,
            group: vec![],
            error: None,
        });
    } else if state.excerpt.is_none() {
        hit.on_hover_text("点击回听原话，右键定位到完整转写");
    }
}

pub(super) fn citation(
    hit: egui::Response,
    note: &Note,
    sources: &[usize],
    state: &mut Option<Excerpt>,
) {
    let source = &note.lines[sources[0]];
    let id = hit.id;
    if let Some(e) = state.as_mut().filter(|e| e.badge == id) {
        e.anchor = (!hit.clicked()).then_some(hit.rect);
    } else if hit.clicked() {
        *state = Some(Excerpt {
            badge: id,
            line: source.id.clone(),
            anchor: Some(hit.rect),
            autoplay: true,
            group: sources.iter().map(|&i| note.lines[i].id.clone()).collect(),
            error: None,
        });
    } else if state.is_none() {
        let hint = if sources.len() == 1 {
            stamp(source.start)
        } else {
            format!("{} 段原话", sources.len())
        };
        hit.on_hover_text(format!("{hint} · 点击回听，右键定位"));
    }
}

enum Action {
    Keep,
    Toggle,
    Close,
    Locate,
    Show(usize),
}

impl App {
    pub(super) fn show_excerpt(&mut self, ctx: &egui::Context, i: usize) {
        let Some(mut e) = self.ui_state.excerpt.take() else {
            return;
        };
        let note = &self.notes[i];
        let anchor = e.anchor.take().filter(|_| {
            (if !e.group.is_empty() {
                self.ui_state.assistant
            } else {
                self.tab == 0
            }) && self.ui_state.dialog.is_none()
        });
        let Some((anchor, line)) = anchor.zip(note.lines.iter().find(|l| l.id == e.line)) else {
            self.player = None;
            return;
        };
        let (start, me, duration) = (line.start, line.speaker == "我", line.end - line.start);
        let ready = !note.active || self.clock.elapsed() > line.end + 2.;
        let action = e.bubble(
            ctx,
            anchor,
            line,
            note.speaker(&line.speaker),
            ready,
            self.player.is_some() || e.autoplay,
        );
        if let Action::Show(index) = action {
            self.player = None;
            e.line = e.group[index].clone();
            e.autoplay = true;
            e.error = None;
            self.ui_state.excerpt = Some(e);
            ctx.request_repaint();
            return;
        }
        if matches!(action, Action::Close | Action::Locate) {
            self.player = None;
            if matches!(action, Action::Locate) {
                self.tab = 1;
                self.ui_state.chat.jump = Some(e.line);
            }
            ctx.request_repaint();
            return;
        }
        if e.autoplay || matches!(action, Action::Toggle) {
            if ready && (e.autoplay || self.player.is_none()) {
                e.error = self
                    .play(start, me, Some(duration))
                    .err()
                    .map(|err| err.to_string());
            } else {
                self.player = None;
            }
            e.autoplay = false;
            ctx.request_repaint();
        }
        self.ui_state.excerpt = Some(e);
    }
}

impl Excerpt {
    fn bubble(
        &self,
        ctx: &egui::Context,
        anchor: Rect,
        line: &Line,
        name: &str,
        ready: bool,
        playing: bool,
    ) -> Action {
        let screen = ctx.screen_rect().shrink(12.);
        let width = screen.width().clamp(248., 344.);
        let below = screen.bottom() - anchor.bottom();
        let above = anchor.top() - screen.top();
        let up = below < MAX_HEIGHT && above > below;
        let x = anchor.left().min(screen.right() - width).max(screen.left());
        let y = if up {
            anchor.top() - 10.
        } else {
            anchor.bottom() + 10.
        };
        let mut action = Action::Keep;
        let area = egui::Area::new(self.badge.with("excerpt"))
            .order(egui::Order::Foreground)
            .pivot(if up {
                Align2::LEFT_BOTTOM
            } else {
                Align2::LEFT_TOP
            })
            .fixed_pos(pos2(x, y))
            .default_size(vec2(width, MAX_HEIGHT))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(WHITE)
                    .stroke(Stroke::new(1.0_f32, EDGE))
                    .corner_radius(13)
                    .inner_margin(Margin::symmetric(14, 10))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(22, 41, 73, 32),
                    })
                    .show(ui, |ui| {
                        ui.set_width(width - 30.);
                        // Ignore the previous frame's measured height when sizing the scroll viewport.
                        ui.set_max_height(MAX_HEIGHT);
                        ui.visuals_mut().clip_rect_margin = 0.;
                        ui.spacing_mut().item_spacing.y = 5.;
                        action = controls(ui, name, line.start, ready, playing);
                        if self.group.len() > 1 {
                            let count = self.group.len();
                            let index = self
                                .group
                                .iter()
                                .position(|id| id == &self.line)
                                .unwrap_or_default();
                            let (bar, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 28.),
                                egui::Sense::hover(),
                            );
                            left(
                                ui,
                                bar.left_center() + vec2(3., 0.),
                                &format!("引用原话   {} / {}", index + 1, count),
                                12.,
                                false,
                                MUTED,
                            );
                            let end = bar.right_center() - vec2(10., 0.);
                            if glyph(ui, end - vec2(32., 0.), "chevron.left", "上一段原话", false)
                            {
                                action = Action::Show((index + count - 1) % count);
                            }
                            if glyph(ui, end, "chevron.right", "下一段原话", false) {
                                action = Action::Show((index + 1) % count);
                            }
                        }
                        egui::ScrollArea::vertical()
                            .id_salt(&self.line)
                            .max_height(TEXT_HEIGHT)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        label(&line.text, 14., false, INK)
                                            .line_height(Some(LINE_HEIGHT)),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                            });
                        if let Some(reason) = &self.error {
                            ui.label(label("暂时无法回听", 12., false, MUTED))
                                .on_hover_text(reason);
                        }
                    });
                if ui.is_visible() {
                    pointer(ui, anchor.center().x, up);
                }
            });
        ctx.input(|input| {
            let pos = input.pointer.interact_pos();
            let inside = pos.is_some_and(|p| area.response.rect.contains(p));
            if input.key_pressed(egui::Key::Escape)
                || (input.pointer.any_click()
                    && !inside
                    && pos.is_some_and(|p| !anchor.contains(p)))
            {
                Action::Close
            } else if inside && input.pointer.secondary_clicked() {
                Action::Locate
            } else {
                action
            }
        })
    }
}

fn controls(ui: &mut Ui, name: &str, start: f64, ready: bool, playing: bool) -> Action {
    let mut action = Action::Keep;
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), egui::Sense::hover());
    let at = bar.left_center() + vec2(12., 0.);
    if ready {
        let (icon, hint) = if playing {
            ("stop.fill", "停止回听")
        } else {
            ("play.fill", "重新播放")
        };
        if glyph(ui, at, icon, hint, playing) {
            action = Action::Toggle;
        }
    } else {
        icon(ui, at, "waveform", 15., ACCENT);
    }
    let end = bar.right_center() - vec2(10., 0.);
    if glyph(ui, end, "xmark", "关闭", false) {
        action = Action::Close;
    }
    if glyph(
        ui,
        end - vec2(32., 0.),
        "arrow.up.right",
        "定位到完整转写",
        false,
    ) {
        action = Action::Locate;
    }
    let time = left(ui, at + vec2(22., 0.), &stamp(start), 12., false, MUTED);
    let speaker = Rect::from_min_max(
        pos2(time.right() + 12., bar.top()),
        pos2(end.x - 52., bar.bottom()),
    );
    clipped(ui, speaker, name, 13., true, INK);

    action
}

fn pointer(ui: &Ui, x: f32, up: bool) {
    let x = x.clamp(ui.min_rect().left() + 18., ui.min_rect().right() - 18.);
    let p = pos2(
        x,
        if up {
            ui.min_rect().bottom() - 1.
        } else {
            ui.min_rect().top() + 1.
        },
    );
    let points = vec![
        p - vec2(8., 0.),
        p + vec2(0., if up { 8. } else { -8. }),
        p + vec2(8., 0.),
    ];
    ui.painter().add(egui::Shape::convex_polygon(
        points.clone(),
        WHITE,
        Stroke::NONE,
    ));
    ui.painter()
        .add(egui::Shape::line(points, Stroke::new(1.0_f32, EDGE)));
}
