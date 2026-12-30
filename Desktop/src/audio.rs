pub(crate) use realtime::stream_file;
mod playback;
pub(crate) use playback::Playback;
pub(crate) mod diagnostics;
mod realtime;
mod window;
use window::Feed;
pub(crate) use window::Resampler;
mod timeline;
pub(crate) use timeline::turn_speaker;
mod options;
use crate::{model::*, Event};
use anyhow::{bail, ensure, Context, Result};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    SampleFormat,
};
pub use options::{FileOptions, LiveOptions};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::{Duration, Instant},
};
pub fn record(
    note: Note,
    config: Config,
    mic: bool,
    stop: Arc<AtomicBool>,
    tx: Sender<Event>,
    clock: crate::session::Clock,
) {
    std::thread::spawn(move || {
        let mut tracks = vec![];
        for me in [false, true] {
            if me && !mic {
                continue;
            }
            let (n, c, s, sender) = (note.clone(), config.clone(), stop.clone(), tx.clone());
            let clock = clock.clone();
            tracks.push(std::thread::spawn(move || {
                if let Err(e) = track(n, c, me, s.clone(), sender.clone(), clock) {
                    let _ = sender.send(Event::Notice(format!(
                        "{}录音失败：{}",
                        if me { "麦克风" } else { "系统" },
                        e
                    )));
                    if !me {
                        s.store(true, Ordering::Release)
                    }
                }
            }));
        }
        for handle in tracks {
            if handle.join().is_err() {
                stop.store(true, Ordering::Release);
                let _ = tx.send(Event::Notice("录音进程意外结束，请检查本场录音".into()));
            }
        }
        let _ = tx.send(Event::Stopped);
    });
}

// Compare against active recording time, excluding every pause. WASAPI can
// stop delivering packets entirely when all applications are silent.
fn loopback_needs_silence(clock: &crate::session::Clock, sent: u64) -> bool {
    !clock.is_paused() && clock.elapsed() - sent as f64 / 16000. >= 0.20
}

fn loopback_silence_frames(
    clock: &crate::session::Clock,
    sent: u64,
    rate: u32,
    final_flush: bool,
) -> usize {
    if clock.is_paused() {
        return 0;
    }
    let lag = clock.elapsed() - sent as f64 / 16000.;
    let fill = if final_flush {
        if lag < 0.02 {
            return 0;
        }
        lag.min(0.25)
    } else {
        if !loopback_needs_silence(clock, sent) {
            return 0;
        }
        (lag - 0.05).clamp(0.05, 0.25)
    };
    (fill * rate as f64).round() as usize
}

fn capture_frame(paused: &AtomicBool, frame: Vec<f32>) -> Vec<f32> {
    if paused.load(Ordering::Acquire) {
        Vec::new()
    } else {
        frame
    }
}

fn track(
    n: Note,
    c: Config,
    me: bool,
    stop: Arc<AtomicBool>,
    tx: Sender<Event>,
    clock: crate::session::Clock,
) -> Result<()> {
    let (push, rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(200);
    let overrun = stop.clone();
    let full_tx = tx.clone();
    let paused = clock.paused.clone();
    let post = move |v: Vec<f32>| {
        // Discard paused audio before enqueueing. Even if the disk worker is
        // busy when the user resumes, it cannot write or upload those frames.
        let v = capture_frame(&paused, v);
        if push.try_send(v).is_err() && !overrun.swap(true, Ordering::AcqRel) {
            let _ = full_tx.send(Event::Notice("磁盘写入速度不足，已停止记录".into()));
        }
    };
    #[cfg(target_os = "macos")]
    if !me {
        let mut tap = objc2::rc::autoreleasepool(|_| crate::tap::Tap::new(post))?;
        let rate = tap.rate;
        tap.play()?;
        return consume(n, c, me, stop, tx, clock, 1, rate, rx, move || tap.pause());
    }
    let host = cpal::default_host();
    let device = if me {
        host.default_input_device()
    } else {
        host.default_output_device()
    }
    .context("没有可用设备")?;
    let format = if me {
        device.default_input_config()?
    } else {
        device.default_output_config()?
    };
    let input: cpal::StreamConfig = format.clone().into();
    let channels = input.channels as usize;
    let rate = input.sample_rate.0;
    let error = stop.clone();
    let err_tx = tx.clone();
    let fail = move |e: cpal::StreamError| {
        let _ = err_tx.send(Event::Notice(format!("设备断开：{e}")));
        error.store(true, Ordering::Release)
    };
    // The WASAPI backend opens the rendering endpoint in loopback mode.
    let stream = match format.sample_format() {
        SampleFormat::F32 => device.build_input_stream(
            &input,
            move |data: &[f32], _| post(data.to_vec()),
            fail,
            None,
        )?,
        SampleFormat::I16 => device.build_input_stream(
            &input,
            move |data: &[i16], _| post(data.iter().map(|s| *s as f32 / 32768.).collect()),
            fail,
            None,
        )?,
        _ => bail!("暂不支持的音频设备格式"),
    };
    stream.play()?;
    consume(n, c, me, stop, tx, clock, channels, rate, rx, move || {
        Ok(stream.pause()?)
    })
}

#[allow(clippy::too_many_arguments)]
fn consume(
    n: Note,
    c: Config,
    me: bool,
    stop: Arc<AtomicBool>,
    tx: Sender<Event>,
    clock: crate::session::Clock,
    channels: usize,
    rate: u32,
    rx: std::sync::mpsc::Receiver<Vec<f32>>,
    pause: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let mut pause = Some(pause);
    ensure!(
        channels > 0 && (8000..=384000).contains(&rate),
        "录音采样率不受支持"
    );
    let path = folder(&n.id).join(if me { "mic.wav" } else { "system.wav" });
    let mut file = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 16000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;

    let options = c.live_asr.clone();
    let mut wire = Resampler::new(rate, options.rate());
    let wire_rate = options.rate();
    let mut was_paused = false;
    let mut local = Resampler::new(rate, 16000);
    let mut local_samples = Vec::new();
    let mut pcm = Vec::new();
    let mut sent = 0u64;

    let mut peak = 0f32;

    let mut last_input = Instant::now();
    let worker = if !c.speech.trim().is_empty() {
        let feed = Arc::new(Feed::new(options.rate()));
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut group = DefaultHasher::new();
        n.id.hash(&mut group);
        let asr = realtime::Transcriber {
            meeting: group.finish(),
            endpoint: realtime::ENDPOINT,
            feed: feed.clone(),
            words: c.terms(&n.project),
            key: c.speech,
            options,
            me,
            tx: tx.clone(),
        };
        let handle =
            std::thread::spawn(move || {
                match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt.block_on(asr.run()),
                    Err(_) => {
                        let _ = asr
                            .tx
                            .send(Event::Notice("转写无法启动，本地录音继续保存".into()));
                    }
                }
            });
        Some((feed, handle))
    } else {
        None
    };
    // Even on a device or disk error, close the input and join the transcript
    // worker before announcing Stopped. No late utterances can leak into the next session.
    let recording = (|| -> Result<()> {
        let mut topped_up = false;
        loop {
            let ended = stop.load(Ordering::Acquire);
            if ended {
                if let Some(pause) = pause.take() {
                    pause()?;
                }
            }
            let data = match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(v) => v,
                Err(_) if ended => {
                    if !me && cfg!(windows) && !topped_up {
                        topped_up = true;
                        let frames = loopback_silence_frames(&clock, sent, rate, true);
                        if frames > 0 {
                            vec![0.; channels * frames]
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => bail!("录音设备已断开"),
                // Some backends stop callbacks completely. Treat a paused timeout just like
                // a discarded audio callback, flushing once and rearming the watchdog.
                Err(_) if stop.load(Ordering::Acquire) => continue,
                Err(_) if clock.is_paused() => Vec::new(),
                Err(_) if (me || !cfg!(windows)) && last_input.elapsed().as_secs() >= 5 => {
                    bail!("未收到音频，请检查录音权限和当前声音设备")
                }
                Err(_) if !me && cfg!(windows) => {
                    // Loopback may deliver no frames while the endpoint is silent. Keep timestamps and pause state in sync.
                    if clock.is_paused() {
                        if was_paused {
                            continue;
                        }
                        Vec::new()
                    } else {
                        let frames = loopback_silence_frames(&clock, sent, rate, false);
                        if frames == 0 {
                            continue;
                        }
                        vec![0.; channels * frames]
                    }
                }
                Err(_) => continue,
            };

            last_input = Instant::now();
            if data.is_empty() {
                if !was_paused {
                    was_paused = true;
                    file.flush()?;
                    local = Resampler::new(rate, 16000);
                    wire = Resampler::new(rate, wire_rate);
                    if let Some((feed, _)) = &worker {
                        feed.pause();
                    }

                    if !me {
                        peak = 0.;
                        if sent > 0 {
                            let _ = tx.send(Event::Level(0.));
                        }
                    }
                }
                continue;
            }
            was_paused = false;
            let convert = |f: f32| (f.clamp(-1., 1.) * 32767.) as i16;
            for row in data.chunks_exact(channels) {
                let value = row.iter().sum::<f32>() / channels as f32;
                local.push(value, |s| local_samples.push(convert(s)));
                if worker.is_some() {
                    wire.push(value, |s| pcm.push(convert(s)));
                }
            }
            for sample in local_samples.drain(..) {
                file.write_sample(sample)?;
                sent += 1;

                if !me {
                    peak = peak.max(sample.unsigned_abs() as f32 / 32768.);
                    if sent.is_multiple_of(3200) {
                        let _ = tx.send(Event::Level(peak.sqrt()));
                        peak = 0.;
                    }
                }
                if sent.is_multiple_of(32000) {
                    file.flush()?;
                }
            }
            if let Some((feed, handle)) = &worker {
                if !handle.is_finished() {
                    feed.append(&pcm);
                }
                pcm.clear();
            }
            if ended && topped_up {
                break;
            }
        }

        Ok(())
    })();
    if let Some(pause) = pause.take() {
        let _ = pause();
    }
    if recording.is_err() && !me {
        stop.store(true, Ordering::Release);
    }
    if let Some((feed, _)) = &worker {
        feed.finish();
    }
    let finalized = file.finalize();
    if let Some((_, thread)) = worker {
        if thread.join().is_err() {
            let _ = tx.send(Event::Notice("转写服务意外结束".into()));
        }
    }
    recording?;
    Ok(finalized?)
}

use crate::platform::codec::decoder_until;
pub(crate) fn decoder(
    path: &std::path::Path,
) -> Result<rodio::Decoder<std::io::BufReader<std::fs::File>>> {
    decoder_until(path, &AtomicBool::new(false))
}

// A mono rodio output can omit the right channel. Mix all channels before
// resampling, for both ASR uploads and voice enrollment.

pub(crate) fn mono16k(
    decoder: impl rodio::Source<Item = i16>,
) -> Result<impl Iterator<Item = i16>> {
    let channels = decoder.channels();
    ensure!(
        (1..=8).contains(&channels) && (8000..=384000).contains(&decoder.sample_rate()),
        "录音采样率或声道数不受支持"
    );
    let mut sum = 0i32;
    let mut count = 0;
    let mut converter = Resampler::new(decoder.sample_rate(), 16000);
    Ok(decoder
        .filter_map(move |sample| {
            sum += i32::from(sample);
            count += 1;
            if count != channels {
                return None;
            }
            let frame = sum as f32 / f32::from(channels);
            sum = 0;
            count = 0;
            // At most two output samples per input frame (8 kHz minimum).
            let mut output = [0i16; 2];
            let mut len = 0;
            converter.push(frame, |sample| {
                output[len] = sample as i16;
                len += 1;
            });
            Some(output.into_iter().take(len))
        })
        .flatten())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;
    #[test]
    fn no_callbacks_while_paused_can_resume_after_watchdog_deadline() {
        let note = Note::new("pause without packets", "test");
        note.save().unwrap();
        let dir = folder(&note.id);
        let (pcm, frames) = std::sync::mpsc::channel();
        let (tx, events) = std::sync::mpsc::channel();
        let clock = crate::session::Clock::default();
        clock.set(true);
        let stop = Arc::new(AtomicBool::new(false));
        let active = stop.clone();
        let watch = clock.clone();
        let worker = std::thread::spawn(move || {
            consume(
                note,
                Config::default(),
                false,
                active,
                tx,
                watch,
                1,
                16000,
                frames,
                || Ok(()),
            )
        });
        std::thread::sleep(Duration::from_millis(5300));
        assert!(!worker.is_finished());
        assert!(events.try_recv().is_err());
        clock.set(false);
        pcm.send(vec![0.5; 16000]).unwrap();
        let level = events.recv_timeout(Duration::from_secs(2));
        stop.store(true, Ordering::Release);
        worker.join().unwrap().unwrap();
        assert!(matches!(level,Ok(Event::Level(v)) if v>0.5));
        assert_eq!(
            hound::WavReader::open(dir.join("system.wav"))
                .unwrap()
                .len(),
            16000
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn paused_loopback_never_inserts_wall_clock_silence() {
        let clock = crate::session::Clock::default();
        clock.set(true);
        std::thread::sleep(Duration::from_millis(240));
        assert!(!loopback_needs_silence(&clock, 0));
        assert_eq!(loopback_silence_frames(&clock, 0, 48000, false), 0);
        clock.set(false);
        assert!(!loopback_needs_silence(&clock, 0));
        std::thread::sleep(Duration::from_millis(225));
        assert!(loopback_needs_silence(&clock, 0));
        assert!(loopback_silence_frames(&clock, 0, 48000, false) >= 4800);
        assert!(!loopback_needs_silence(&clock, 16000));
    }

    #[cfg(windows)]
    #[test]
    fn silent_windows_loopback_stays_synced_and_pauses_cleanly() {
        let note = Note::new("silent-sync", "test");
        let dir = folder(&note.id);
        note.save().unwrap();
        let (_tx_pcm, frames) = std::sync::mpsc::channel::<Vec<f32>>();
        let (tx, events) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let clock = crate::session::Clock::default();
        let stop_c = stop.clone();
        let clock_c = clock.clone();
        let worker = std::thread::spawn(move || {
            consume(
                note,
                Config::default(),
                false,
                stop_c,
                tx,
                clock_c,
                2,
                48000,
                frames,
                || Ok(()),
            )
        });
        std::thread::sleep(Duration::from_millis(450));
        clock.set(true);
        std::thread::sleep(Duration::from_millis(350));
        clock.set(false);
        std::thread::sleep(Duration::from_millis(450));
        let expected_secs = clock.elapsed();
        stop.store(true, Ordering::Release);
        worker.join().unwrap().unwrap();
        let reader = hound::WavReader::open(dir.join("system.wav")).unwrap();
        let actual_secs = reader.duration() as f64 / 16000.;
        assert!(
            (actual_secs - expected_secs).abs() <= 0.12,
            "actual={actual_secs:.3}s expected={expected_secs:.3}s"
        );
        assert!(events
            .try_iter()
            .any(|evt| matches!(evt, Event::Level(v) if v == 0.)));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn paused_callbacks_never_reach_audio_or_advance_its_clock() {
        let note = Note::new("pause", "test");
        let dir = folder(&note.id);
        note.save().unwrap();
        let (pcm, frames) = std::sync::mpsc::channel();
        let paused = AtomicBool::new(false);
        for (is_paused, value) in [(false, 0.5), (true, -1.), (true, -1.), (false, 0.25)] {
            paused.store(is_paused, Ordering::Release);
            pcm.send(capture_frame(&paused, vec![value; 16000]))
                .unwrap();
        }
        consume(
            note,
            Config::default(),
            false,
            Arc::new(AtomicBool::new(true)),
            std::sync::mpsc::channel().0,
            crate::session::Clock::default(),
            1,
            16000,
            frames,
            || {
                drop(pcm);
                Ok(())
            },
        )
        .unwrap();
        let mut reader = hound::WavReader::open(dir.join("system.wav")).unwrap();
        assert_eq!(reader.duration(), 32000);
        assert!(reader.samples::<i16>().all(|s| s.unwrap() > 0));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn capture_drains_audio_and_supports_seeking() {
        for (rate, channels) in [(48000u32, 1), (44100, 2)] {
            let n = Note::new("fixture", "test");
            let dir = folder(&n.id);
            n.save().unwrap();
            let (pcm, frames) = std::sync::mpsc::channel();
            let (tx, events) = std::sync::mpsc::channel();
            for i in 0..30 {
                pcm.send(
                    (0..rate / 10)
                        .flat_map(|s| {
                            let phase = (i * rate / 10 + s) as f32 * 440. * std::f32::consts::TAU
                                / rate as f32;
                            std::iter::repeat_n(phase.sin() * 0.4, channels)
                        })
                        .collect(),
                )
                .unwrap();
            }
            // Stop with three seconds queued and verify that all samples make it to disk.
            consume(
                n,
                Config::default(),
                false,
                Arc::new(AtomicBool::new(true)),
                tx,
                crate::session::Clock::default(),
                channels,
                rate,
                frames,
                || {
                    drop(pcm);
                    Ok(())
                },
            )
            .unwrap();
            let wav = dir.join("system.wav");
            let reader = hound::WavReader::open(&wav).unwrap();
            assert_eq!(reader.len(), 48000);
            assert_eq!(reader.spec().sample_rate, 16000);
            assert_eq!(reader.spec().channels, 1);
            assert!(!dir.join("mic.wav").exists());
            assert!(events
                .try_iter()
                .any(|evt| matches!(evt,Event::Level(v) if v>0.5)));
            let mut decoder =
                rodio::Decoder::new(std::io::BufReader::new(std::fs::File::open(&wav).unwrap()))
                    .unwrap();
            decoder.try_seek(Duration::from_secs(2)).unwrap();
            assert!(
                decoder
                    .take_duration(Duration::from_millis(350))
                    .filter(|s| s.unsigned_abs() > 1000)
                    .count()
                    > 4800
            );
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}

#[cfg(test)]
#[path = "contract.rs"]
mod contract;
