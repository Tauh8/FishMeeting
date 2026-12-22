use anyhow::{ensure, Context, Result};
use std::sync::atomic::{AtomicBool, Ordering};

pub fn decoder_until(
    path: &std::path::Path,
    cancel: &AtomicBool,
) -> Result<rodio::Decoder<std::io::BufReader<std::fs::File>>> {
    ensure!(!cancel.load(Ordering::Acquire), "已取消播放");
    let file = std::fs::File::open(path)?;
    std::panic::catch_unwind(move || rodio::Decoder::new(std::io::BufReader::new(file)))
        .map_err(|_| anyhow::anyhow!("音轨无法定位"))?
        .context("无法解码录音")
}
pub fn upload_file(pcm: &std::path::Path) -> std::path::PathBuf {
    pcm.to_owned()
}
pub fn prepare_upload(pcm: &std::path::Path, _: &std::path::Path) -> Result<()> {
    ensure!(pcm.metadata()?.len() > 44, "录音文件为空");
    Ok(())
}
