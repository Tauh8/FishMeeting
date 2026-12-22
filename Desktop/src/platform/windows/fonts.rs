use std::path::PathBuf;
fn fonts(names: [&str; 2]) -> Vec<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()))
        .join("Fonts");
    names.into_iter().map(|n| dir.join(n)).collect()
}
pub fn regular() -> Vec<PathBuf> {
    fonts(["segoeui.ttf", "arial.ttf"])
}
pub fn bold() -> Vec<PathBuf> {
    fonts(["seguisb.ttf", "arialbd.ttf"])
}
pub fn cjk(bold: bool) -> Vec<PathBuf> {
    if bold {
        fonts(["msyhbd.ttc", "msyh.ttc"])
    } else {
        fonts(["msyh.ttc", "simsun.ttc"])
    }
}
