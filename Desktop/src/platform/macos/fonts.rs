use std::path::PathBuf;
pub fn regular() -> Vec<PathBuf> {
    vec!["/System/Library/Fonts/SFNS.ttf".into()]
}
pub fn bold() -> Vec<PathBuf> {
    vec!["/System/Library/Fonts/Avenir Next.ttc".into()]
}
pub fn cjk(_: bool) -> Vec<PathBuf> {
    let mut paths = std::fs::read_dir("/System/Library/AssetsV2/com_apple_MobileAsset_Font8")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("AssetData/PingFang.ttc"))
        .collect::<Vec<_>>();
    paths.extend([
        PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
        PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"),
    ]);
    paths
}
