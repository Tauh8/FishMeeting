pub mod activity;
pub mod codec;
pub mod fonts;
pub mod preferences;
pub mod screen;
pub mod updates;
use std::{path::Path, process::Command};
#[cfg(not(test))]
pub fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA"))
        .join("FishMeeting")
}
#[cfg(not(test))]
pub fn library_dir() -> std::path::PathBuf {
    root().join("Library/meetings")
}
#[cfg(not(test))]
pub fn support() -> std::path::PathBuf {
    root()
}
pub fn reveal(path: &Path) -> std::io::Result<()> {
    let mut command = Command::new("explorer.exe");
    if !path.is_dir() {
        command.arg("/select,");
    }
    command.arg(path).spawn().map(|_| ())
}
pub fn privacy() {
    let _ = Command::new("explorer.exe")
        .arg("ms-settings:privacy-microphone")
        .spawn();
}
