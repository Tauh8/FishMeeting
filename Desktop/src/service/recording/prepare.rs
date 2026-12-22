// Keep imported audio in a private staging directory until the entire
// transcript has been received. Original recordings are read-only.
use super::recognize;
use crate::model::{folder, id, Config, Line, Note};
use anyhow::{ensure, Context, Result};
use rodio::Source;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Recording(PathBuf);
impl Drop for Recording {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Recording {
    fn private() -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("fishmeeting-{}", id()));
        crate::platform::private_dir().create(&dir)?;
        Ok(Self(dir))
    }
    fn pcm(&self) -> PathBuf {
        self.0.join("source.wav")
    }
    fn copy(&self) -> PathBuf {
        #[cfg(windows)]
        {
            self.pcm()
        }
        #[cfg(target_os = "macos")]
        {
            self.0.join("import.m4a")
        }
    }
    pub(super) fn new(path: &Path, streaming: bool) -> Result<Self> {
        let source = path.canonicalize()?;
        ensure!(
            source.is_file() && source.metadata()?.len() > 0,
            "录音文件不可用"
        );
        let work = Self::private()?;
        let decoder =
            crate::audio::decoder(&source).context("无法读取音轨，请选择可播放的本机录音或视频")?;
        let duration = decoder.total_duration().map(|d| d.as_secs_f64());
        const LONG: &str = "文件识别仅支持小于 5 小时的录音，请分段导入或改用流式识别";
        let mut wav = hound::WavWriter::create(
            work.pcm(),
            hound::WavSpec {
                channels: 1,
                sample_rate: 16000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for sample in crate::audio::mono16k(decoder)? {
            wav.write_sample(sample)?;
            ensure!(streaming || wav.duration() < 5 * 3600 * 16000, "{LONG}");
        }
        ensure!(wav.duration() > 0, "录音中没有可读取的音轨");
        // rodio 0.20 Symphonia estimates may exceed integral durations by
        // up to u32::MAX nanoseconds. Use real frame count for billing limits.
        ensure!(
            duration.is_none_or(|t| wav.duration() as f64 / 16000. + 5. >= t),
            "音轨未完整读取，原文件已保留"
        );
        wav.finalize()?;
        if streaming {
            return Ok(work);
        }
        #[cfg(target_os = "macos")]
        {
            let ok = crate::audio::run_converter(
                std::process::Command::new("/usr/bin/afconvert")
                    .args(["-f", "m4af", "-d", "aac@16000", "-b", "48000"])
                    .arg(work.pcm())
                    .arg(work.copy()),
                &std::sync::atomic::AtomicBool::new(false),
            )?;
            ensure!(
                ok && work.copy().metadata()?.len() > 0,
                "无法生成导入录音，请检查磁盘空间"
            );
        }
        Ok(work)
    }
    pub(super) fn transcribe(&self, c: &Config, project: &str) -> Result<Vec<Line>> {
        if c.file_asr.streaming {
            crate::audio::stream_file(&self.pcm(), c, project)
        } else {
            let file = self.copy();
            recognize(
                &file,
                file.extension()
                    .and_then(|s| s.to_str())
                    .context("无效文件")?,
                c,
                project,
            )
        }
    }
    fn publish(&self, n: &Note) -> Result<()> {
        let dest = folder(&n.id);
        crate::platform::private_dir()
            .recursive(true)
            .create(crate::library::directory())?;
        crate::platform::private_dir().create(&dest)?;
        let save = || -> Result<()> {
            let copy = dest.join("system.wav");
            fs::copy(self.pcm(), &copy)?;
            fs::OpenOptions::new().write(true).open(copy)?.sync_all()?;
            n.save()
        };
        if let Err(err) = save() {
            let _ = fs::remove_dir_all(dest);
            return Err(err);
        }
        Ok(())
    }
}

pub(crate) fn import_note(path: &Path, c: &Config, project: &str) -> Result<Note> {
    ensure!(!c.speech.trim().is_empty(), "请先填写豆包 API Key");
    let recording = Recording::new(path, c.file_asr.streaming)?;
    let mut n = Note::new(
        &path.file_stem().unwrap_or_default().to_string_lossy(),
        project,
    );
    n.placeholder = Some(true);
    n.lines = recording.transcribe(c, project)?;
    recording.publish(&n)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn right_channel_only_survives_downmix_and_staged_publish() {
        let stage = Recording::private().unwrap();
        let input = stage.0.join("stereo.wav");
        let mut w = hound::WavWriter::create(
            &input,
            hound::WavSpec {
                channels: 2,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for i in 0..96000 {
            w.write_sample(0i16).unwrap();
            w.write_sample(((i as f32 * 0.05).sin() * 16000.) as i16)
                .unwrap();
        }
        w.finalize().unwrap();
        let work = Recording::new(&input, false).unwrap();
        let upload = crate::audio::decoder(&work.copy()).unwrap();
        assert!(upload.into_iter().any(|s| s > 3000));
        let tmp = work.0.clone();
        let mut reader = hound::WavReader::open(work.pcm()).unwrap();
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.spec().sample_rate, 16000);
        assert!(reader.samples::<i16>().any(|s| s.unwrap() > 6000));
        let n = Note::new("录音", "测试");
        let dest = folder(&n.id);
        work.publish(&n).unwrap();
        assert!(work.publish(&n).is_err()); // Never overwrite a published meeting
        assert!(dest.join("meeting.json").exists());
        let replay = crate::audio::decoder(&dest.join("system.wav")).unwrap();
        assert_eq!(replay.channels(), 1);
        assert_eq!(replay.sample_rate(), 16000);
        assert!(replay.into_iter().any(|s| s > 3000));
        fs::remove_dir_all(dest).unwrap();
        drop(work);
        assert!(!tmp.exists());
        assert!(input.exists());
    }
}
