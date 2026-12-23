use super::decoder_until;
use anyhow::{Context, Result};
use rodio::Source;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, OnceLock,
    },
    thread,
    time::Duration,
};

pub(crate) struct Playback {
    cancel: Arc<AtomicBool>,
    worker: thread::JoinHandle<()>,
    failure: Arc<OnceLock<String>>,
}
impl Drop for Playback {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
impl Playback {
    pub fn finished(&self) -> bool {
        self.worker.is_finished()
    }

    pub fn failure(&self) -> Option<&str> {
        self.failure.get().map(String::as_str)
    }

    pub fn start(dir: PathBuf, t: f64, me: bool, duration: Option<f64>) -> Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let failure = Arc::new(OnceLock::new());
        let result = failure.clone();
        let worker = thread::Builder::new()
            .name("playback".into())
            .spawn(move || {
                let run = || -> Result<()> {
                    let source = source(&dir, t, me, duration, &token)?;
                    if token.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    let (_stream, handle) =
                        rodio::OutputStream::try_default().context("无法打开音频输出设备")?;
                    let sink = rodio::Sink::try_new(&handle)?;
                    if !token.load(Ordering::Acquire) {
                        sink.append(source);
                        while !sink.empty() && !token.load(Ordering::Acquire) {
                            thread::sleep(Duration::from_millis(25));
                        }
                    }
                    Ok(())
                };
                if let Err(error) = run() {
                    if !token.load(Ordering::Acquire) {
                        let _ = result.set(error.to_string());
                    }
                }
            })?;
        Ok(Self {
            cancel,
            worker,
            failure,
        })
    }
}

type Sound = Box<dyn Source<Item = i16> + Send>;

fn source(
    dir: &Path,
    t: f64,
    me: bool,
    duration: Option<f64>,
    cancel: &AtomicBool,
) -> Result<Sound> {
    let system = crate::library::track(dir, false);
    let mic = crate::library::track(dir, true);
    let offset = if duration.is_some() {
        (t - 0.07).max(0.)
    } else {
        t
    };
    let open = |path: &Path| -> Result<_> {
        let mut d = decoder_until(path, cancel)?;
        if offset > 0. {
            d.try_seek(Duration::try_from_secs_f64(offset)?)
                .map_err(|_| anyhow::anyhow!("无法定位录音时间"))?;
        }
        Ok(d)
    };
    if duration.is_none() && system.is_file() && mic.is_file() {
        let a = open(&system)?;
        // A failed microphone capture must not block listening to the other track.
        return Ok(match open(&mic) {
            Ok(b) => Box::new(a.amplify(0.7).mix(b.amplify(0.7))),
            Err(_) => Box::new(a),
        });
    }
    let track = if me || (!system.is_file() && duration.is_none()) {
        mic
    } else {
        system
    };
    let path = if track.is_file() {
        track
    } else {
        fs::read_dir(dir)?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.file_stem() == Some(std::ffi::OsStr::new("import")))
            .context("找不到录音")?
    };
    if let Some(length) = duration {
        let span = Duration::try_from_secs_f64(length.max(0.1) + (t - offset) + 0.09)?;
        #[cfg(target_os = "macos")]
        if let Some(clip) = crate::platform::clip::read(&path, offset, span, cancel) {
            return Ok(Box::new(clip));
        }
        Ok(Box::new(open(&path)?.take_duration(span)))
    } else {
        Ok(Box::new(open(&path)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whole_meeting_mixes_tracks_and_sentence_plays_only_requested_source() {
        let dir = std::env::temp_dir().join(crate::model::id());
        fs::create_dir(&dir).unwrap();
        for (file, sample) in [("system.wav", 2000i16), ("mic.wav", 8000i16)] {
            let mut w = hound::WavWriter::create(
                dir.join(file),
                hound::WavSpec {
                    channels: 1,
                    sample_rate: 16000,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )
            .unwrap();
            for _ in 0..32000 {
                w.write_sample(sample).unwrap();
            }
            w.finalize().unwrap();
        }
        let token = AtomicBool::new(false);
        let mixed = source(&dir, 0., false, None, &token)
            .unwrap()
            .next()
            .unwrap();
        assert!((6990..=7010).contains(&mixed));
        for (me, sample) in [(false, 2000), (true, 8000)] {
            let mut clip = source(&dir, 0.5, me, Some(0.2), &token).unwrap();
            assert_eq!(clip.next(), Some(sample));
            assert!((5600..=5800).contains(&clip.count()));
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
