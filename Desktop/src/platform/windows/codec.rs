use super::{activity::Com, clean_windows_path};
use crate::{audio::Resampler, model::id};
use anyhow::{bail, ensure, Context, Result};
use std::{
    fs::{File, OpenOptions},
    io::{BufReader, BufWriter, Seek, SeekFrom},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use windows::{core::PCWSTR, Win32::Media::MediaFoundation::*};
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;

struct Mf;
impl Mf {
    unsafe fn start() -> Result<Self> {
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        Ok(Self)
    }
}
impl Drop for Mf {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

fn wide_path(path: &Path) -> Vec<u16> {
    clean_windows_path(path)
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

fn open_rodio(path: &Path) -> Result<rodio::Decoder<BufReader<File>>> {
    let file = File::open(path)?;
    std::panic::catch_unwind(move || rodio::Decoder::new(BufReader::new(file)))
        .map_err(|_| anyhow::anyhow!("音轨无法定位"))?
        .context("无法解码录音")
}

fn decode_media_foundation(
    source: &Path,
    cancel: &AtomicBool,
) -> Result<rodio::Decoder<BufReader<File>>> {
    ensure!(!cancel.load(Ordering::Acquire), "已取消播放");
    let wide = wide_path(source);
    let mut file = unsafe {
        let _com = Com::init().context("COM 初始化失败")?;
        let _mf = Mf::start().context("Media Foundation 初始化失败")?;
        let reader = MFCreateSourceReaderFromURL(PCWSTR(wide.as_ptr()), None)?;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, true)?;
        let partial = MFCreateMediaType()?;
        partial.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        partial.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        partial.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        reader.SetCurrentMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, None, &partial)?;
        let actual = reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32)?;
        let channels = actual.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as u16;
        let sample_rate = actual.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
        ensure!(
            (1..=8).contains(&channels) && (8000..=384000).contains(&sample_rate),
            "录音采样率或声道数不受支持"
        );
        let temp_path = std::env::temp_dir().join(format!("fishmeeting-decode-{}.wav", id()));
        let mut temp_file = OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(&temp_path)?;
        {
            let mut wav = hound::WavWriter::new(
                BufWriter::with_capacity(64 * 1024, &mut temp_file),
                hound::WavSpec {
                    channels,
                    sample_rate,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )?;
            loop {
                ensure!(!cancel.load(Ordering::Acquire), "已取消播放");
                let mut flags = 0u32;
                let mut sample = None;
                reader.ReadSample(
                    MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )?;
                if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                    break;
                }
                let Some(sample) = sample else { continue };
                let buf = sample.ConvertToContiguousBuffer()?;
                let mut ptr = std::ptr::null_mut();
                let mut len = 0u32;
                buf.Lock(&mut ptr, None, Some(&mut len))?;
                let bytes = std::slice::from_raw_parts(ptr, len as usize);
                let write_res = (|| -> Result<()> {
                    for pair in bytes.chunks_exact(2) {
                        wav.write_sample(i16::from_le_bytes([pair[0], pair[1]]))?;
                    }
                    Ok(())
                })();
                let _ = buf.Unlock();
                write_res?;
            }
            ensure!(wav.duration() > 0, "录音中没有可读取的音轨");
            wav.finalize()?;
        }
        temp_file
    };
    file.seek(SeekFrom::Start(0))?;
    std::panic::catch_unwind(move || rodio::Decoder::new(BufReader::new(file)))
        .map_err(|_| anyhow::anyhow!("音轨无法定位"))?
        .context("无法解码录音")
}

pub fn decoder_until(path: &Path, cancel: &AtomicBool) -> Result<rodio::Decoder<BufReader<File>>> {
    ensure!(!cancel.load(Ordering::Acquire), "已取消播放");
    let source = path.canonicalize()?;
    ensure!(source.is_file(), "请选择本机音频或视频文件");
    let ext = source
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "m4a" | "aac" | "mp4" | "mov" | "m4v" | "wma") {
        if let Ok(d) = decode_media_foundation(&source, cancel) {
            return Ok(d);
        }
        return open_rodio(&source);
    }
    match open_rodio(&source) {
        Ok(d) => Ok(d),
        Err(first_err) => decode_media_foundation(&source, cancel).or(Err(first_err)),
    }
}

fn encode_aac_m4a(pcm: &Path, dest: &Path) -> Result<()> {
    const OUT_RATE: u32 = 44100;
    const CHUNK_SAMPLES: usize = 4410;
    let mut reader = hound::WavReader::open(pcm)?;
    let spec = reader.spec();
    ensure!(
        spec.channels == 1 && spec.sample_format == hound::SampleFormat::Int,
        "仅支持单声道 PCM"
    );
    let mut resampler = Resampler::new(spec.sample_rate, OUT_RATE);
    let wide_dest = wide_path(dest);
    unsafe {
        let _com = Com::init().context("COM 初始化失败")?;
        let _mf = Mf::start().context("Media Foundation 初始化失败")?;
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.context("无法创建属性")?;
        attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        let writer = MFCreateSinkWriterFromURL(PCWSTR(wide_dest.as_ptr()), None, Some(&attrs))?;
        let out_type = MFCreateMediaType()?;
        out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        out_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
        out_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        out_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, OUT_RATE)?;
        out_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
        out_type.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 12000)?;
        out_type.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
        let stream = writer.AddStream(&out_type)?;
        let in_type = MFCreateMediaType()?;
        in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        in_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        in_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        in_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, OUT_RATE)?;
        in_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
        in_type.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2)?;
        in_type.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, OUT_RATE * 2)?;
        writer.SetInputMediaType(stream, &in_type, None)?;
        writer.BeginWriting()?;
        let mut chunk = Vec::with_capacity(CHUNK_SAMPLES);
        let mut written_samples = 0u64;
        let flush_chunk = |samples: &mut Vec<i16>, total: &mut u64| -> Result<()> {
            if samples.is_empty() {
                return Ok(());
            }
            let byte_len = (samples.len() * 2) as u32;
            let buf = MFCreateMemoryBuffer(byte_len)?;
            let mut ptr = std::ptr::null_mut();
            buf.Lock(&mut ptr, None, None)?;
            let dst = std::slice::from_raw_parts_mut(ptr, byte_len as usize);
            for (dst_pair, &s) in dst.chunks_exact_mut(2).zip(samples.iter()) {
                dst_pair.copy_from_slice(&s.to_le_bytes());
            }
            buf.Unlock()?;
            buf.SetCurrentLength(byte_len)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buf)?;
            let start_100ns = (*total * 10_000_000 / u64::from(OUT_RATE)) as i64;
            let dur_100ns = (samples.len() as u64 * 10_000_000 / u64::from(OUT_RATE)) as i64;
            sample.SetSampleTime(start_100ns)?;
            sample.SetSampleDuration(dur_100ns)?;
            writer.WriteSample(stream, &sample)?;
            *total += samples.len() as u64;
            samples.clear();
            Ok(())
        };
        for sample in reader.samples::<i16>() {
            let s = sample?;
            resampler.push(f32::from(s), |out| {
                chunk.push(out.clamp(i16::MIN as f32, i16::MAX as f32) as i16);
            });
            if chunk.len() >= CHUNK_SAMPLES {
                flush_chunk(&mut chunk, &mut written_samples)?;
            }
        }
        flush_chunk(&mut chunk, &mut written_samples)?;
        if written_samples == 0 {
            bail!("录音文件为空");
        }
        writer.Finalize()?;
    }
    Ok(())
}

pub fn prepare_upload(pcm: &Path) -> Result<PathBuf> {
    ensure!(pcm.metadata()?.len() > 44, "录音文件为空");
    let dest = pcm.with_extension("m4a");
    match encode_aac_m4a(pcm, &dest) {
        Ok(()) if dest.metadata().is_ok_and(|m| m.len() > 0) => Ok(dest),
        _ => {
            let _ = std::fs::remove_file(&dest);
            Ok(pcm.to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;

    #[test]
    fn media_foundation_round_trips_aac_m4a_and_deletes_temp_wav() {
        let dir = std::env::temp_dir().join(format!("fishmeeting-mf-test-{}", id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("source.wav");
        let mut w = hound::WavWriter::create(
            &wav_path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 16000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for i in 0..32000 {
            let v = ((i as f32 * 440. * std::f32::consts::TAU / 16000.).sin() * 14000.) as i16;
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
        let uploaded = prepare_upload(&wav_path).unwrap();
        assert_eq!(uploaded.extension().and_then(|s| s.to_str()), Some("m4a"));
        assert!(uploaded.metadata().unwrap().len() < wav_path.metadata().unwrap().len());
        let mut decoded = decoder_until(&uploaded, &AtomicBool::new(false)).unwrap();
        decoded
            .try_seek(std::time::Duration::from_millis(500))
            .unwrap();
        let samples: Vec<i16> = decoded.take(4000).collect();
        assert!(samples.iter().any(|&s| s.unsigned_abs() > 3000));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
