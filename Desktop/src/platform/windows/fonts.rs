use eframe::egui;
pub fn install_fonts(fonts: &mut egui::FontDefinitions) {
    let folder = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()),
    )
    .join("Fonts");
    for (key, paths) in [
        ("SF", ["segoeui.ttf", "arial.ttf"]),
        ("Avenir", ["seguisb.ttf", "arialbd.ttf"]),
        ("常规", ["msyh.ttc", "simsun.ttc"]),
        ("中粗", ["msyhbd.ttc", "msyh.ttc"]),
    ] {
        if let Some(data) = paths
            .iter()
            .find_map(|f| std::fs::read(folder.join(f)).ok())
        {
            fonts
                .font_data
                .insert(key.into(), egui::FontData::from_owned(data).into());
        }
    }
}
