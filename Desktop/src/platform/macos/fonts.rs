use eframe::egui::{self, FontData};
use std::sync::OnceLock;

pub(crate) fn install_fonts(fonts: &mut egui::FontDefinitions) {
    static CJK: OnceLock<Vec<u8>> = OnceLock::new();
    let data = CJK.get_or_init(|| {
        let paths = std::fs::read_dir("/System/Library/AssetsV2/com_apple_MobileAsset_Font8");
        paths
            .into_iter()
            .flatten()
            .flatten()
            .find_map(|e| std::fs::read(e.path().join("AssetData/PingFang.ttc")).ok())
            .or_else(|| std::fs::read("/System/Library/Fonts/PingFang.ttc").ok())
            .or_else(|| std::fs::read("/System/Library/Fonts/STHeiti Light.ttc").ok())
            .unwrap_or_default()
    });
    let mut regular = 0;
    let mut bold = 0;
    for i in 0..ttf_parser::fonts_in_collection(data).unwrap_or(1) {
        if let Ok(face) = ttf_parser::Face::parse(data, i) {
            for n in face.names().into_iter().filter(|n| n.name_id == 6) {
                match n.to_string().as_deref() {
                    Some("PingFangSC-Regular") => regular = i,
                    Some("PingFangSC-Semibold") => bold = i,
                    _ => {}
                }
            }
        }
    }
    for (key, index) in [("常规", regular), ("中粗", bold)] {
        if !data.is_empty() {
            let mut font = FontData::from_static(data);
            font.index = index;
            fonts.font_data.insert(key.into(), font.into());
        }
    }
    if let Ok(bytes) = std::fs::read("/System/Library/Fonts/Avenir Next.ttc") {
        fonts
            .font_data
            .insert("Avenir".into(), FontData::from_owned(bytes).into());
    }
    if let Ok(bytes) = std::fs::read("/System/Library/Fonts/SFNS.ttf") {
        fonts
            .font_data
            .insert("SF".into(), FontData::from_owned(bytes).into());
    }
}
