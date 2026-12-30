use super::*;
#[path = "icons.rs"]
mod icons;
use egui::{
    epaint::{Mesh, Shadow},
    ColorImage, FontFamily, FontId, TextureOptions,
};
pub(crate) fn install_fonts(fonts: &mut egui::FontDefinitions) {
    use std::collections::BTreeMap;
    use std::sync::OnceLock;
    // Both platforms select the correct face in a TrueType collection,
    // falling back to the first face if its PostScript name is unavailable.
    static FILES: OnceLock<BTreeMap<std::path::PathBuf, Vec<u8>>> = OnceLock::new();
    let choices = [
        (
            "latin",
            crate::platform::fonts::regular(),
            &["SFPro-Regular", "SegoeUI"][..],
        ),
        (
            "latin-bold",
            crate::platform::fonts::bold(),
            &["AvenirNext-DemiBold", "SegoeUI-Semibold"][..],
        ),
        (
            "常规",
            crate::platform::fonts::cjk(false),
            &["PingFangSC-Regular", "MicrosoftYaHei"][..],
        ),
        (
            "中粗",
            crate::platform::fonts::cjk(true),
            &["PingFangSC-Semibold", "MicrosoftYaHei-Bold"][..],
        ),
    ];
    static CACHE: OnceLock<BTreeMap<&'static str, egui::FontData>> = OnceLock::new();
    let faces = CACHE.get_or_init(|| {
        let mut fonts = BTreeMap::new();
        let files = FILES.get_or_init(|| {
            let mut result = BTreeMap::new();
            for (_, paths, _) in &choices {
                for path in paths {
                    if result.contains_key(path) {
                        break;
                    }
                    if let Ok(data) = std::fs::read(path) {
                        result.insert(path.clone(), data);
                        break;
                    }
                }
            }
            result
        });
        for (key, paths, names) in choices {
            for path in paths {
                let Some(data) = files.get(&path) else {
                    continue;
                };
                let count = ttf_parser::fonts_in_collection(data).unwrap_or(1);
                let index = (0..count)
                    .find(|i| {
                        ttf_parser::Face::parse(data, *i).ok().is_some_and(|f| {
                            f.names()
                                .into_iter()
                                .filter(|n| n.name_id == 6)
                                .filter_map(|n| n.to_string())
                                .any(|n| names.contains(&n.as_str()))
                        })
                    })
                    .unwrap_or(0);
                if ttf_parser::Face::parse(data, index).is_err() {
                    continue;
                }
                let mut face = egui::FontData::from_static(data);
                face.index = index;
                fonts.insert(key, face);
                break;
            }
        }
        fonts
    });
    for (key, face) in faces {
        fonts.font_data.insert(key.to_string(), face.clone().into());
    }
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (family, keys) in [
        (FontFamily::Proportional, ["latin", "常规"]),
        (FontFamily::Name("bold".into()), ["latin-bold", "中粗"]),
    ] {
        let mut names = keys
            .into_iter()
            .filter(|k| fonts.font_data.contains_key(*k))
            .map(String::from)
            .collect::<Vec<_>>();
        names.extend(fallback.clone());
        fonts.families.insert(family, names);
    }
}

pub(super) fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, FontFamily::Name("bold".into()))
    } else {
        FontId::proportional(size)
    }
}
pub(super) fn label(t: &str, size: f32, bold: bool, c: Color32) -> RichText {
    RichText::new(t).font(font(size, bold)).color(c)
}
pub(super) fn text(
    ui: &Ui,
    at: Pos2,
    anchor: Align2,
    t: &str,
    size: f32,
    bold: bool,
    c: Color32,
) -> Rect {
    ui.painter().text(at, anchor, t, font(size, bold), c)
}
pub(super) fn left(ui: &Ui, at: Pos2, t: &str, size: f32, bold: bool, c: Color32) -> Rect {
    text(ui, at, Align2::LEFT_CENTER, t, size, bold, c)
}
pub(super) fn center(ui: &Ui, at: Pos2, t: &str, size: f32, bold: bool, c: Color32) {
    text(ui, at, Align2::CENTER_CENTER, t, size, bold, c);
}
pub(super) fn clipped(ui: &Ui, r: Rect, t: &str, size: f32, bold: bool, c: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(t.to_string(), font(size, bold), c);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width().max(0.));
    let g = ui.painter().layout_job(job);
    ui.painter()
        .with_clip_rect(r)
        .galley(r.left_center() - vec2(0., g.size().y * 0.5), g, c);
}
pub(super) fn box_at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub(super) fn tile(ui: &Ui, r: Rect, radius: u8, fill: Color32, border: Color32) {
    ui.painter().rect(
        r,
        radius,
        fill,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
}
pub(super) fn shadow(ui: &Ui, r: Rect, radius: u8, blur: u8, alpha: u8) {
    let shadow = Shadow {
        offset: [0, (blur / 4) as i8],
        blur,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(22, 30, 43, alpha),
    };
    ui.painter().add(shadow.as_shape(r, radius));
}
pub(super) fn line(ui: &Ui, a: Pos2, b: Pos2) {
    ui.painter()
        .line_segment([a, b], Stroke::new(1.0_f32, LINE));
}

fn texture(ui: &Ui, key: &str, f: impl FnOnce() -> Option<ColorImage>) -> Option<TextureHandle> {
    let id = Id::new(("asset", key));
    if let Some(tex) = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(tex);
    }
    let tex = ui.ctx().load_texture(key, f()?, TextureOptions::LINEAR);
    ui.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}
pub(super) fn icon(ui: &Ui, at: Pos2, name: &str, size: f32, tint: Color32) {
    // The top bar includes a history shortcut which is not in the bundled icon set.
    if name == "clock.arrow.circlepath" {
        let point = |x, y| at + vec2(x, y) * (size / 24.);
        let stroke = Stroke::new((size / 12.).max(1.25), tint);
        let arc = (0..=28)
            .map(|i| {
                let angle = -2.83 + i as f32 * (5.32 / 28.);
                point(9. * angle.cos(), 9. * angle.sin())
            })
            .collect();
        ui.painter().add(egui::Shape::line(arc, stroke));
        for parts in [
            [(-10., -9.), (-10., -2.), (-4., -2.)],
            [(0., -5.), (0., 0.), (4., 2.)],
        ] {
            ui.painter().add(egui::Shape::line(
                parts.map(|(x, y)| point(x, y)).to_vec(),
                stroke,
            ));
        }
        return;
    }
    let up = name == "chevron.up";
    let name = if up { "chevron.down" } else { name };
    if let Some(tex) = texture(ui, name, || {
        let data = icons::get(name)?;
        let mask = image::load_from_memory(data).ok()?.to_rgba8();
        Some(ColorImage::from_rgba_unmultiplied(
            [mask.width() as usize, mask.height() as usize],
            mask.as_raw(),
        ))
    }) {
        let sz = tex.size_vec2();
        let r = Rect::from_center_size(at, sz * (size / sz.max_elem()));
        ui.painter().image(
            tex.id(),
            r,
            if up {
                Rect::from_min_max(pos2(0., 1.), pos2(1., 0.))
            } else {
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))
            },
            tint,
        );
    }
}

pub(super) fn fish(ui: &Ui, at: Pos2, side: f32) {
    if let Some(tex) = texture(ui, "fish", || {
        let img = image::load_from_memory(include_bytes!("../../../Support/Brand/FishMeeting.png"))
            .ok()?
            .thumbnail(512, 512)
            .to_rgba8();
        Some(ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        ))
    }) {
        let mut mesh = Mesh::with_texture(tex.id());
        mesh.add_rect_with_uv(
            Rect::from_center_size(at, Vec2::splat(side)),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            WHITE,
        );
        mesh.rotate(egui::emath::Rot2::from_angle(-0.122), at);
        ui.painter().add(mesh);
    }
}
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0., 1.))
}
pub(super) fn target(ui: &mut Ui, r: Rect, id: impl std::hash::Hash) -> egui::Response {
    let response = ui
        .interact(r, ui.id().with(id), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.has_focus() && !ui.input(|i| i.pointer.any_down()) {
        ui.painter().rect_stroke(
            r.expand(2.),
            10,
            Stroke::new(2.0_f32, ACCENT),
            egui::StrokeKind::Outside,
        );
    }
    response
}
pub(super) fn glyph(ui: &mut Ui, at: Pos2, symbol: &str, hint: &str, active: bool) -> bool {
    let r = Rect::from_center_size(at, Vec2::splat(29.));
    let hit = target(ui, r, ("tool", hint)).on_hover_text(hint);
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, hint));
    if hit.hovered() || active {
        tile(ui, r, 9, PALE, CLEAR);
    }
    icon(
        ui,
        at,
        symbol,
        15.,
        if active || hit.hovered() {
            ACCENT
        } else {
            MUTED
        },
    );
    hit.clicked()
}
pub(super) fn row_toggle(ui: &mut Ui, r: Rect, center: Pos2, key: &str, current: bool) -> bool {
    let hit = target(ui, r, key);
    hit.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), current, key)
    });
    let v = ui.ctx().animate_bool_with_time(hit.id, current, 0.14);
    let track = Rect::from_center_size(center, vec2(35., 20.));
    tile(
        ui,
        track,
        12,
        mix(Color32::from_rgb(198, 207, 221), ACCENT, v),
        CLEAR,
    );
    let at = track.left_center() + vec2(10. + v * 15., 0.);
    shadow(ui, Rect::from_center_size(at, Vec2::splat(16.)), 8, 3, 26);
    ui.painter().circle_filled(at, 8., WHITE);
    hit.clicked()
}
pub(super) fn segments(ui: &mut Ui, r: Rect, id: &str, items: &[&str], selected: &mut usize) {
    tile(ui, r, 8, SUBTLE, CLEAR);
    let w = (r.width() - 4.) / items.len() as f32;
    for (i, name) in items.iter().enumerate() {
        let cell = box_at(
            r.left() + 2. + i as f32 * w,
            r.top() + 2.,
            w,
            r.height() - 4.,
        );
        let response = target(ui, cell, (id, i));
        if response.clicked() {
            *selected = i;
        }
        let on = *selected == i;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), on, *name)
        });
        if on {
            tile(
                ui,
                cell,
                6,
                if r.height() >= 38. { PALE } else { WHITE },
                TINT,
            );
        } else if response.hovered() {
            tile(ui, cell, 6, HOVER, CLEAR);
        }
        center(
            ui,
            cell.center(),
            name,
            13.,
            on,
            if on { ACCENT } else { MUTED },
        );
    }
}
pub(super) fn child(ui: &mut Ui, r: Rect, id: impl std::hash::Hash) -> Ui {
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    inner.set_clip_rect(r.intersect(ui.clip_rect()));
    inner
}
pub(super) fn field(
    ui: &mut Ui,
    r: Rect,
    key: &str,
    value: &mut String,
    hint: &str,
) -> egui::Response {
    let mut inner = child(ui, r, key);
    inner.add_sized(
        r.size(),
        TextEdit::singleline(value)
            .id(Id::new(key))
            .frame(false)
            .margin(0.)
            .vertical_align(Align::Center)
            .font(font(14., false))
            .hint_text(label(hint, 14., false, MUTED)),
    )
}

fn provider_mark(id: &str) -> Option<&'static [u8]> {
    macro_rules! mark {
        ($name:literal) => {
            include_bytes!(concat!("../../../Support/ProviderLogos/", $name, ".png"))
        };
    }
    Some(match id {
        "deepseek" => mark!("deepseek-color"),
        "qwen" => mark!("bailian-color"),
        "glm" => mark!("zhipu-color"),
        "volcengine-ark" | "volcengine" => mark!("volcengine-color"),
        "openai" => mark!("openai"),
        "gemini" => mark!("gemini-color"),
        "moonshot" | "kimi" => mark!("kimi-color"),
        "siliconflow" => mark!("siliconcloud-color"),
        "openrouter" => mark!("openrouter-color"),
        "xai" => mark!("grok"),
        _ => return None,
    })
}

pub(super) fn provider_logo(ui: &Ui, id: &str, at: Pos2, side: f32) {
    if let Some(tex) = texture(ui, &format!("provider/{id}"), || {
        let img = image::load_from_memory(provider_mark(id)?).ok()?.to_rgba8();
        Some(ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        ))
    }) {
        let size = tex.size_vec2();
        ui.painter().image(
            tex.id(),
            Rect::from_center_size(at, size * (side / size.max_elem())),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            WHITE,
        );
    } else {
        icon(ui, at, "globe", side * 0.84, MUTED);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn original_logos_decode_for_each_service() {
        for id in [
            "deepseek",
            "qwen",
            "glm",
            "volcengine-ark",
            "openai",
            "gemini",
            "moonshot",
            "siliconflow",
            "openrouter",
            "xai",
        ] {
            let img = image::load_from_memory(super::provider_mark(id).unwrap()).unwrap();
            assert!(img.width() >= 64 && img.height() >= 64);
        }
    }
}
