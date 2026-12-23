// Read only the requested AAC recording segment. Long or unsupported clips
// fall back to the regular streaming decoder in audio::playback.
use objc2_audio_toolbox::*;
use objc2_core_audio_types::*;
use objc2_core_foundation::CFURL;
use rodio::buffer::SamplesBuffer;
use std::{
    path::Path,
    ptr::NonNull,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

struct File(ExtAudioFileRef);
impl Drop for File {
    fn drop(&mut self) {
        // SAFETY: created only after a successful open, with no other owner.
        unsafe {
            ExtAudioFileDispose(self.0);
        }
    }
}

pub(crate) fn read(
    path: &Path,
    start: f64,
    span: Duration,
    cancel: &AtomicBool,
) -> Option<SamplesBuffer<i16>> {
    if !path.extension()?.eq_ignore_ascii_case("m4a")
        || span > Duration::from_secs(60)
        || !start.is_finite()
        || start < 0.
        || cancel.load(Ordering::Acquire)
    {
        return None;
    }
    let url = CFURL::from_file_path(path)?;
    let mut handle = std::ptr::null_mut();
    let ok = |status: i32| (status == 0).then_some(());
    // SAFETY: the URL and out pointer live across the synchronous call.
    ok(unsafe { ExtAudioFileOpenURL(&url, NonNull::from(&mut handle)) })?;
    let file = File(NonNull::new(handle)?.as_ptr());
    let mut size = size_of::<AudioStreamBasicDescription>() as u32;
    let mut src = std::mem::MaybeUninit::<AudioStreamBasicDescription>::zeroed();
    // SAFETY: both property buffers match the AudioToolbox ASBD size and alignment.
    ok(unsafe {
        ExtAudioFileGetProperty(
            file.0,
            kExtAudioFileProperty_FileDataFormat,
            NonNull::from(&mut size),
            NonNull::from(&mut src).cast(),
        )
    })?;
    if size as usize != size_of::<AudioStreamBasicDescription>() {
        return None;
    }
    // SAFETY: the property read filled the entire zero-initialized description.
    let src = unsafe { src.assume_init() };
    let channels = src.mChannelsPerFrame;
    if !(1..=2).contains(&channels) || !(8000.0..=192000.0).contains(&src.mSampleRate) {
        return None;
    }
    let mut dst = AudioStreamBasicDescription {
        mSampleRate: 16000.,
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
        mBytesPerPacket: channels * 2,
        mFramesPerPacket: 1,
        mBytesPerFrame: channels * 2,
        mChannelsPerFrame: channels,
        mBitsPerChannel: 16,
        mReserved: 0,
    };
    // SAFETY: dst matches the requested format property. The file remains owned here.
    unsafe {
        ok(ExtAudioFileSetProperty(
            file.0,
            kExtAudioFileProperty_ClientDataFormat,
            size,
            NonNull::from(&mut dst).cast(),
        ))?;
        // The seek offset is in the original file's sample rate.
        ok(ExtAudioFileSeek(
            file.0,
            (start * src.mSampleRate).round() as i64,
        ))?;
    }
    let count = (span.as_secs_f64() * dst.mSampleRate).ceil() as usize;
    let mut pcm = vec![0i16; count * channels as usize];
    let mut written = 0;
    while written < count {
        if cancel.load(Ordering::Acquire) {
            return None;
        }
        let mut frames = (count - written).min(4096) as u32;
        let mut buffers = AudioBufferList {
            mNumberBuffers: 1,
            mBuffers: [AudioBuffer {
                mNumberChannels: channels,
                mDataByteSize: frames * dst.mBytesPerFrame,
                mData: pcm[written * channels as usize..].as_mut_ptr().cast(),
            }],
        };
        // SAFETY: one interleaved i16 buffer, capacity >= frames * channels,
        // borrowed only for the duration of this synchronous read.
        ok(unsafe {
            ExtAudioFileRead(
                file.0,
                NonNull::from(&mut frames),
                NonNull::from(&mut buffers),
            )
        })?;
        if frames == 0 {
            break;
        }
        written += frames as usize;
    }
    if written == 0 {
        return None;
    }
    pcm.truncate(written * channels as usize);
    Some(SamplesBuffer::new(channels as u16, 16000, pcm))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_only_the_requested_m4a_interval() {
        let folder = std::env::temp_dir().join(crate::model::id());
        std::fs::create_dir(&folder).unwrap();
        let wav = folder.join("tone.wav");
        let path = folder.join("system.m4a");
        let mut signal = hound::WavWriter::create(
            &wav,
            hound::WavSpec {
                channels: 1,
                sample_rate: 16000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for i in 0..32000 {
            let y = if i < 16000 {
                0
            } else {
                (14000. * (i as f32 * std::f32::consts::TAU * 440. / 16000.).sin()) as i16
            };
            signal.write_sample(y).unwrap();
        }
        signal.finalize().unwrap();
        crate::platform::codec::prepare_upload(&wav, &path).unwrap();
        let stop = AtomicBool::new(false);
        let sample = |t| read(&path, t, Duration::from_millis(250), &stop);
        let early = sample(0.3).unwrap().collect::<Vec<_>>();
        let late = sample(1.4).unwrap().collect::<Vec<_>>();
        assert_eq!((early.len(), late.len()), (4000, 4000));
        assert!(early.iter().all(|v| v.unsigned_abs() < 100));
        assert!(late.iter().filter(|v| v.unsigned_abs() > 1000).count() > 3200);
        stop.store(true, Ordering::Release);
        assert!(sample(1.4).is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
