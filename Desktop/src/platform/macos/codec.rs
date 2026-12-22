use crate::model::id;
use anyhow::bail;
use anyhow::{ensure, Context, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(crate) fn run_converter(
    command: &mut std::process::Command,
    cancel: &AtomicBool,
) -> Result<bool> {
    use std::process::Stdio;
    ensure!(!cancel.load(Ordering::Acquire), "已停止");
    let mut child = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None)
                if !cancel.load(Ordering::Acquire)
                    && start.elapsed() < Duration::from_secs(600) =>
            {
                std::thread::sleep(Duration::from_millis(30))
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                result?;
                bail!("音轨转换已取消或超时")
            }
        }
    }
}

// rodio 0.20 assumes MP4 seeking never fails during initialization. Core Audio
// handles these containers first; raw files also get a native fallback when
// Symphonia rejects a codec. Unlink staging files as soon as the file is open.

pub fn decoder_until(
    path: &std::path::Path,
    cancel: &AtomicBool,
) -> Result<rodio::Decoder<std::io::BufReader<std::fs::File>>> {
    use std::{
        fs,
        io::BufReader,
        os::unix::fs::DirBuilderExt,
        path::{Path, PathBuf},
        process::Command,
    };
    struct Stage(PathBuf);
    impl Drop for Stage {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let open = |p: &Path| -> Result<_> {
        let file = fs::File::open(p)?;
        std::panic::catch_unwind(move || rodio::Decoder::new(BufReader::new(file)))
            .map_err(|_| anyhow::anyhow!("音轨无法定位"))?
            .context("无法解码录音")
    };
    let source = path.canonicalize()?;
    ensure!(source.is_file(), "请选择本机音频或视频文件");
    let ext = source
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !matches!(ext.as_str(), "m4a" | "aac" | "mp4" | "mov" | "m4v" | "caf") {
        if let Ok(d) = open(&source) {
            return Ok(d);
        }
    }
    let dir = std::env::temp_dir().join(format!("fishmeeting-decode-{}", id()));
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let stage = Stage(dir);
    let decoded = stage.0.join("decoded.wav");
    let convert = |input: &Path| -> Result<bool> {
        run_converter(
            Command::new("/usr/bin/afconvert")
                .args(["-f", "WAVE", "-d", "LEI16@16000"])
                .arg(input)
                .arg(&decoded),
            cancel,
        )
    };
    if !convert(&source)? {
        let _ = fs::remove_file(&decoded);
        let audio = stage.0.join("extracted.m4a");
        let ok = run_converter(
            Command::new("/usr/bin/avconvert")
                .args(["--preset", "PresetAppleM4A", "--source"])
                .arg(&source)
                .arg("--output")
                .arg(&audio),
            cancel,
        )?;
        ensure!(
            ok && convert(&audio)?,
            "无法提取音轨，请选择可播放的本机录音或视频"
        );
    }
    open(&decoded)
}

pub fn upload_file(pcm: &std::path::Path) -> std::path::PathBuf {
    pcm.with_extension("m4a")
}
pub fn prepare_upload(pcm: &std::path::Path, dest: &std::path::Path) -> Result<()> {
    let ok = run_converter(
        std::process::Command::new("/usr/bin/afconvert")
            .args(["-f", "m4af", "-d", "aac@16000", "-b", "48000"])
            .arg(pcm)
            .arg(dest),
        &std::sync::atomic::AtomicBool::new(false),
    )?;
    ensure!(
        ok && dest.metadata()?.len() > 0,
        "无法生成导入录音，请检查磁盘空间"
    );
    Ok(())
}
