use super::*;
use crate::export::{Content, Format};

impl App {
    pub(super) fn export_menu(&mut self, ui: &mut Ui, rect: Rect, i: usize, content: Content) {
        if self.ui_state.exporting {
            center(ui, rect.center(), "导出中…", 13., false, MUTED);
            return;
        }
        let id = ui.make_persistent_id(("export", &self.notes[i].id, self.tab));
        let hit = target(ui, rect, "export-file");
        hit.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!("导出{}", content.label()),
            )
        });
        if hit.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        let open = ui.memory(|m| m.is_popup_open(id));
        if open || hit.hovered() {
            tile(ui, rect, 7, PALE, CLEAR);
        }
        let color = if open || hit.hovered() { ACCENT } else { INK };
        icon(
            ui,
            rect.left_center() + vec2(15., 0.),
            "arrow.down",
            15.,
            color,
        );
        left(
            ui,
            rect.left_center() + vec2(27., 0.),
            "导出",
            13.,
            false,
            color,
        );
        icon(
            ui,
            rect.right_center() - vec2(13., 0.),
            "chevron.down",
            11.,
            color,
        );
        egui::popup_above_or_below_widget(
            ui,
            id,
            &hit,
            egui::AboveOrBelow::Below,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_min_width(189.);
                ui.add_space(4.);
                ui.label(label(
                    &format!("  导出{}", content.label()),
                    12.,
                    true,
                    MUTED,
                ));
                ui.add_space(3.);
                for (format, name) in [(Format::Word, "Word 文档"), (Format::Markdown, "Markdown")]
                {
                    let (area, response) = ui
                        .allocate_exact_size(vec2(ui.available_width(), 34.), egui::Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name)
                    });
                    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if response.hovered() || response.has_focus() {
                        tile(ui, area, 6, PALE, CLEAR);
                    }
                    icon(
                        ui,
                        area.left_center() + vec2(16., 0.),
                        if format == Format::Word {
                            "doc.text"
                        } else {
                            "text.alignleft"
                        },
                        15.,
                        ACCENT,
                    );
                    left(
                        ui,
                        area.left_center() + vec2(31., 0.),
                        name,
                        13.,
                        false,
                        INK,
                    );
                    text(
                        ui,
                        area.right_center() - vec2(9., 0.),
                        Align2::RIGHT_CENTER,
                        &format!(".{}", format.extension()),
                        12.,
                        false,
                        MUTED,
                    );
                    if response.clicked() {
                        ui.memory_mut(|m| m.close_popup());
                        self.export_file(ui.ctx(), i, content, format);
                    }
                }
            },
        );
    }

    fn export_file(&mut self, ctx: &egui::Context, i: usize, content: Content, format: Format) {
        let n = &self.notes[i];
        let Some(mut path) = rfd::FileDialog::new()
            .set_title(format!("导出{}", content.label()))
            .set_file_name(content.filename(&n.title, format))
            .add_filter(
                if format == Format::Word {
                    "Word 文档"
                } else {
                    "Markdown"
                },
                &[format.extension()],
            )
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension(format.extension());
            if path.exists() {
                self.status = "导出失败，同名文件已存在，请重新选择文件名".into();
                return;
            }
        }
        let note = n.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.ui_state.exporting = true;
        std::thread::spawn(move || {
            let result = crate::export::save(&note, content, format, &path)
                .map(|()| path)
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Event::Exported(result));
            ctx.request_repaint();
        });
    }
}
