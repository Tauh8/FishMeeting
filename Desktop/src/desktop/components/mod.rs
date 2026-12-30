use super::*;
mod illustration;
pub(super) use illustration::{empty_state, placeholder, Art};

/// One hit area, label and keyboard stop for an illustrated action.
pub(super) fn illustrated_action(
    ui: &mut Ui,
    r: Rect,
    art: Art,
    title: &str,
    detail: &str,
    selected: bool,
) -> egui::Response {
    let hit = target(ui, r, ("illustrated-action", title));
    hit.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            ui.is_enabled(),
            format!("{title}，{detail}"),
        )
    });
    let hot = hit.hovered() || hit.has_focus();
    let compact = r.width() < 285.;
    let size = if compact {
        44.
    } else if r.height() < 90. {
        52.
    } else {
        68.
    };
    let pad = if compact { 9. } else { 17. };
    let at = r.left_center();
    tile(
        ui,
        r,
        12,
        if hit.is_pointer_button_down_on() || selected {
            PALE
        } else if hot {
            HOVER
        } else {
            WHITE
        },
        if selected || hot { TINT } else { LINE },
    );
    art.draw(ui, at + vec2(pad + size / 2., 0.), size);
    let start = r.left() + pad + size + if compact { 9. } else { 16. };
    let area = box_at(start, at.y - 23., (r.right() - start - 26.).max(1.), 23.);
    clipped(
        ui,
        area,
        title,
        if compact { 14. } else { 15. },
        true,
        if hot || selected { ACCENT } else { INK },
    );
    clipped(
        ui,
        area.translate(vec2(0., 23.)),
        detail,
        if compact { 12. } else { 13. },
        false,
        MUTED,
    );
    icon(
        ui,
        r.right_center() - vec2(if compact { 14. } else { 18. }, 0.),
        "chevron.right",
        12.,
        if hot { ACCENT } else { MUTED },
    );
    if ui
        .painter()
        .layout_no_wrap(detail.to_owned(), font(13., false), MUTED)
        .size()
        .x
        > area.width()
    {
        hit.on_hover_text(detail)
    } else {
        hit
    }
}

pub(super) fn loading(ui: &mut Ui, caption: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        ui.add(egui::Spinner::new().color(ACCENT).size(16.));
        ui.label(label(caption, 13., false, MUTED));
    });
}

pub(super) fn success_notice(ctx: &egui::Context, message: &str) {
    egui::Area::new(Id::new("success-notice"))
        .order(egui::Order::Foreground)
        .interactable(false)
        .anchor(Align2::CENTER_BOTTOM, vec2(RAIL * 0.5, -24.))
        .show(ctx, |ui| {
            Frame::new()
                .fill(INK)
                .corner_radius(16)
                .inner_margin(Margin::symmetric(15, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(16.), egui::Sense::hover());
                        icon(ui, r.center(), "checkmark.circle", 15., WHITE);
                        ui.label(label(message, 13., false, WHITE));
                    });
                });
        });
}

/// Inline validation stays beside the field. Closing it never resets the edit.
pub(crate) fn inline_message(ui: &mut Ui, message: &str, color: Color32) -> bool {
    if message.is_empty() {
        return false;
    }
    ui.push_id(("inline-message", message), |ui| {
        Frame::new()
            .fill(SUBTLE)
            .corner_radius(9)
            .inner_margin(Margin::symmetric(11, 9))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let width = ui.available_width();
                    let at = ui.cursor().min;
                    let close = glyph(ui, at + vec2(width - 12., 11.), "xmark", "关闭提示", false);
                    ui.vertical(|ui| {
                        ui.set_width((width - 35.).max(40.));
                        ui.add(
                            egui::Label::new(
                                label(message, 13., false, color).line_height(Some(20.)),
                            )
                            .wrap(),
                        );
                    });
                    close
                })
                .inner
            })
            .inner
    })
    .inner
}
