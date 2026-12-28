pub mod activity;
pub(crate) mod clip;
pub mod codec;
pub mod fonts;
pub mod preferences;
pub mod screen;
pub mod updates;
use std::{net::Ipv4Addr, path::Path, process::Command};

pub const COMMAND_KEY_LABEL: Option<&str> = None;

#[cfg(not(test))]
fn home() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("HOME").expect("HOME"))
}
#[cfg(not(test))]
pub fn root() -> std::path::PathBuf {
    home().join("Library/Application Support/fishmeeting-rust")
}
#[cfg(not(test))]
pub fn library_dir() -> std::path::PathBuf {
    home().join("FishMeeting/meetings")
}
#[cfg(not(test))]
pub fn support() -> std::path::PathBuf {
    home().join("Library/Application Support/FishMeeting")
}
pub fn reveal(path: &Path) -> std::io::Result<()> {
    let mut command = Command::new("open");
    if !path.is_dir() {
        command.arg("-R");
    }
    command.arg(path).spawn().map(|_| ())
}
pub fn privacy() {
    let _ = Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy")
        .spawn();
}
pub fn lan_ipv4() -> Option<Ipv4Addr> {
    None
}
