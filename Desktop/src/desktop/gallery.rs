use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use egui::{ColorImage, Sense};
use std::collections::VecDeque;

type Key = (String, bool);
#[derive(Default)]
pub(crate) struct Gallery {
    cache: VecDeque<(Key, Option<TextureHandle>)>,
    loading: Option<(Key, Receiver<Option<ColorImage>>)>,
    selected: Option<usize>,
}

fn decode(data: &str, large: bool) -> Option<ColorImage> {
    let bytes = STANDARD.decode(data).ok()?;
    let mut img = image::load_from_memory(&bytes).ok()?;
    let limit = if large { 2560 } else { 960 };
    if img.width().max(img.height()) > limit {
        img = img.thumbnail(limit, limit);
    }
    let rgb = img.into_rgb8();
    Some(ColorImage::from_rgb(
        [rgb.width() as usize, rgb.height() as usize],
        rgb.as_raw(),
    ))
}
impl Gallery {
    #[cfg(test)]
    pub(super) fn current(&self) -> Option<usize> {
        self.selected
    }
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    // Only decode visible frames. Limit both in-flight work and retained GPU
    // memory independently of the number of slides in a recording.
    fn texture(&mut self, ctx: &egui::Context, p: &Photo, large: bool) -> Option<&TextureHandle> {
        let key = (p.id.clone(), large);
        if let Some((_, rx)) = &self.loading {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                result => {
                    let (k, _) = self.loading.take()?;
                    let tex = result
                        .ok()
                        .flatten()
                        .map(|img| ctx.load_texture(&k.0, img, egui::TextureOptions::LINEAR));
                    if k.1 {
                        self.cache.retain(|(key, _)| !key.1);
                    }
                    if self.cache.len() >= 20 {
                        self.cache.pop_front();
                    }
                    self.cache.push_back((k, tex));
                    ctx.request_repaint();
                }
            }
        }
        if let Some(pos) = self.cache.iter().position(|(k, _)| k == &key) {
            let entry = self.cache.remove(pos)?;
            self.cache.push_back(entry);
            return self.cache.back()?.1.as_ref();
        }
        if self.loading.is_none() && (large || self.selected.is_none()) {
            let bytes = p.jpeg.clone();
            let (tx, rx) = channel();
            self.loading = Some((key, rx));
            let wake = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(decode(&bytes, large));
                wake.request_repaint();
            });
        }
        self.cache
            .iter()
            .find(|((id, _), _)| id == &p.id)?
            .1
            .as_ref()
    }

    fn draw(&mut self, ui: &mut Ui, p: &Photo, r: Rect, large: bool) {
        if !ui.is_rect_visible(r) {
            return;
        }
        tile(ui, r, 8, SUBTLE, LINE);
        if let Some(tex) = self.texture(ui.ctx(), p, large) {
            let size = tex.size_vec2();
            let scale = ((r.width() - 4.) / size.x).min((r.height() - 4.) / size.y);
            let frame = Rect::from_center_size(r.center(), size * scale);
            egui::Image::new(tex).corner_radius(6).paint_at(ui, frame);
        } else if self
            .cache
            .iter()
            .any(|((id, full), _)| id == &p.id && *full == large)
        {
            center(ui, r.center(), "画面无法读取", 12., false, MUTED);
        } else {
            icon(ui, r.center(), "photo.on.rectangle", 22., MUTED);
        }
    }

    pub(super) fn thumbnail(&mut self, ui: &mut Ui, photos: &[Photo], i: usize, width: f32) {
        let (r, hit) = ui.allocate_exact_size(vec2(width, width * 9. / 16.), Sense::click());
        self.draw(ui, &photos[i], r, false);
        let hit = hit.on_hover_cursor(egui::CursorIcon::ZoomIn);
        if hit.hovered() || hit.has_focus() {
            ui.painter()
                .rect_stroke(r, 8, Stroke::new(1.5_f32, ACCENT), egui::StrokeKind::Inside);
            let zoom = box_at(r.right() - 35., r.top() + 7., 28., 28.);
            tile(ui, zoom, 7, WHITE, LINE);
            icon(
                ui,
                zoom.center(),
                "arrow.up.left.and.arrow.down.right",
                16.,
                ACCENT,
            );
        }
        if hit.clicked() {
            self.selected = Some(i);
        }
    }

    pub(super) fn photo_times(ui: &mut Ui, note: &Note, i: usize) {
        let photos = &note.photos;
        ui.add_space(2.);
        ui.label(label(&stamp(photos[i].time), 12., false, MUTED));
        let times = note
            .revisits
            .iter()
            .filter(|r| r.photo == photos[i].id)
            .map(|r| stamp(r.time))
            .collect::<Vec<_>>();
        if !times.is_empty() {
            ui.label(label(
                &format!("再次讲解  {}", times.join(" · ")),
                12.,
                false,
                ACCENT,
            ));
        }
    }
    pub(super) fn grid(&mut self, ui: &mut Ui, note: &Note, indices: &[usize], strip: bool) {
        let photos = &note.photos;
        let columns = if strip {
            if ui.available_width() < 475. {
                2
            } else {
                3
            }
        } else if ui.available_width() < 460. {
            1
        } else if ui.available_width() < 780. {
            2
        } else {
            3
        };
        let w = ((ui.available_width() + 14.) / columns as f32 - 14.).floor();
        for row in indices.chunks(columns) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.;
                for &i in row {
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        self.thumbnail(ui, photos, i, w);
                        Self::photo_times(ui, note, i);
                    });
                }
            });
            ui.add_space(9.);
            if strip {
                break;
            }
        }
    }

    pub(super) fn preview(&mut self, ctx: &egui::Context, photos: &[Photo]) {
        let Some(mut i) = self.selected else { return };
        if i >= photos.len() {
            self.selected = None;
            return;
        }
        let mut close = false;
        let screen = ctx.screen_rect();
        let size = vec2(
            (screen.width() - 100.).clamp(200., 1440.),
            (screen.height() - 148.).clamp(120., 970.),
        );
        let modal = egui::Modal::new(Id::new("meeting-frame"))
            .frame(card().inner_margin(14))
            .show(ctx, |ui| {
                ui.set_width(size.x);
                ui.horizontal(|ui| {
                    ui.label(label(
                        &format!("会议画面    {}  /  {}", i + 1, photos.len()),
                        14.,
                        true,
                        INK,
                    ));
                    ui.label(label(&stamp(photos[i].time), 13., false, MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui.button("关闭").clicked();
                        if ui
                            .add_enabled(i + 1 < photos.len(), Button::new("下一张"))
                            .clicked()
                            || ui.input(|k| k.key_pressed(egui::Key::ArrowRight))
                        {
                            i = (i + 1).min(photos.len() - 1);
                        }
                        if ui.add_enabled(i > 0, Button::new("上一张")).clicked()
                            || ui.input(|k| k.key_pressed(egui::Key::ArrowLeft))
                        {
                            i = i.saturating_sub(1);
                        }
                    });
                });
                ui.add_space(8.);
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                self.draw(ui, &photos[i], r, true);
            });
        self.selected = if close || modal.should_close() {
            None
        } else {
            Some(i)
        };
    }
}
