use std::{
    fs,
    path::{Path, PathBuf},
};
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

pub fn private_dir() -> fs::DirBuilder {
    let mut d = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        d.mode(0o700);
    }
    d.recursive(false);
    d
}
pub fn private_file() -> fs::OpenOptions {
    let mut opts = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.create_new(true).write(true);
    opts
}
pub fn voice_paths(binary: &Path) -> anyhow::Result<(PathBuf, PathBuf)> {
    let dir = binary
        .parent()
        .ok_or_else(|| anyhow::anyhow!("应用目录不可用"))?;
    #[cfg(target_os = "macos")]
    let (lib, models) = {
        let base = dir
            .parent()
            .ok_or_else(|| anyhow::anyhow!("应用目录不可用"))?;
        (
            base.join("Frameworks/libonnxruntime.dylib"),
            base.join("Resources"),
        )
    };
    #[cfg(windows)]
    let (lib, models) = (dir.join("onnxruntime.dll"), dir.to_owned());
    Ok((lib, models.join("redimnet2_plus_fp32.onnx")))
}
