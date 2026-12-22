// Core Audio global process tap. The private aggregate contains only this tap,
// so it never activates an input device or mixes a microphone into the system track.
use anyhow::{ensure, Result};
use block2::RcBlock;
use objc2::{runtime::AnyObject, AnyThread};
use objc2_core_audio::*;
use objc2_core_audio_types::*;
use objc2_foundation::{ns_string, NSArray, NSDictionary, NSNumber, NSString, NSUUID};
use std::{mem::size_of, ptr::NonNull};

pub struct Tap {
    tap: u32,
    device: u32,
    io: AudioDeviceIOProcID,
    running: bool,
    pub rate: u32,
}

fn check(status: i32, action: &str) -> Result<()> {
    ensure!(status == 0, "{action}失败（Core Audio {status}）。请在系统设置的「隐私与安全性」中允许 FishMeeting 录制系统音频。");
    Ok(())
}

fn excluded() -> objc2::rc::Retained<NSArray<NSNumber>> {
    let pid = std::process::id();
    let mut obj = 0u32;
    let mut addr = AudioObjectPropertyAddress {
        mSelector: kAudioHardwarePropertyTranslatePIDToProcessObject,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut len = 4;
    let status = unsafe {
        AudioObjectGetPropertyData(
            kAudioObjectSystemObject as u32,
            NonNull::from(&mut addr),
            4,
            (&pid as *const u32).cast(),
            NonNull::from(&mut len),
            NonNull::from(&mut obj).cast(),
        )
    };
    if status == 0 && obj != 0 {
        NSArray::from_retained_slice(&[NSNumber::new_u32(obj)])
    } else {
        NSArray::new()
    }
}

impl Tap {
    pub fn new(post: impl Fn(Vec<f32>) + Send + Sync + 'static) -> Result<Self> {
        let mut stream = Self {
            tap: 0,
            device: 0,
            io: None,
            running: false,
            rate: 0,
        };
        unsafe {
            let desc = CATapDescription::initMonoGlobalTapButExcludeProcesses(
                CATapDescription::alloc(),
                &excluded(),
            );
            desc.setUUID(&NSUUID::new());
            desc.setName(ns_string!("fishmeeting-rust"));
            desc.setPrivate(true);
            desc.setMuteBehavior(CATapMuteBehavior::Unmuted);
            check(
                AudioHardwareCreateProcessTap(Some(&desc), &mut stream.tap),
                "创建系统音频采集",
            )?;

            let yes = NSNumber::new_bool(true);
            let tap_id = desc.UUID().UUIDString();
            let entry = NSDictionary::<NSString, AnyObject>::from_slices(
                &[ns_string!("uid"), ns_string!("drift")],
                &[&tap_id, &yes],
            );
            let taps = NSArray::from_retained_slice(&[entry]);
            let uid = NSUUID::new().UUIDString();
            let props = NSDictionary::<NSString, AnyObject>::from_slices(
                &[
                    ns_string!("uid"),
                    ns_string!("name"),
                    ns_string!("private"),
                    ns_string!("tapautostart"),
                    ns_string!("taps"),
                ],
                &[&uid, ns_string!("fishmeeting-rust"), &yes, &yes, &taps],
            );
            // NSDictionary and CFDictionary are toll-free bridged.
            check(
                AudioHardwareCreateAggregateDevice(
                    &*NonNull::from(&*props).cast().as_ptr(),
                    NonNull::from(&mut stream.device),
                ),
                "创建录音设备",
            )?;

            let mut addr = AudioObjectPropertyAddress {
                mSelector: kAudioDevicePropertyStreams,
                mScope: kAudioObjectPropertyScopeInput,
                mElement: kAudioObjectPropertyElementMain,
            };
            let mut input = 0u32;
            let mut count = 4;
            check(
                AudioObjectGetPropertyData(
                    stream.device,
                    NonNull::from(&mut addr),
                    0,
                    std::ptr::null(),
                    NonNull::from(&mut count),
                    NonNull::from(&mut input).cast(),
                ),
                "获取系统音轨",
            )?;
            ensure!(count == 4 && input != 0, "未找到系统音轨");
            addr.mSelector = kAudioStreamPropertyVirtualFormat;
            addr.mScope = kAudioObjectPropertyScopeGlobal;
            let mut format: AudioStreamBasicDescription = std::mem::zeroed();
            let mut bytes = size_of::<AudioStreamBasicDescription>() as u32;
            check(
                AudioObjectGetPropertyData(
                    input,
                    NonNull::from(&mut addr),
                    0,
                    std::ptr::null(),
                    NonNull::from(&mut bytes),
                    NonNull::from(&mut format).cast(),
                ),
                "读取系统声音格式",
            )?;
            ensure!(
                format.mFormatID == kAudioFormatLinearPCM
                    && format.mFormatFlags & kAudioFormatFlagIsFloat != 0
                    && format.mBitsPerChannel == 32
                    && format.mChannelsPerFrame == 1,
                "系统声音格式不受支持，请切换输出设备"
            );
            stream.rate = format.mSampleRate.round() as u32;
            // Core Audio retains the block. Copy input only for the lifetime of each callback.
            let block = RcBlock::new(
                move |_: NonNull<AudioTimeStamp>,
                      input: NonNull<AudioBufferList>,
                      _: NonNull<AudioTimeStamp>,
                      _: NonNull<AudioBufferList>,
                      _: NonNull<AudioTimeStamp>| {
                    let input = input.as_ref();
                    if input.mNumberBuffers != 1 {
                        return;
                    }
                    let b = &input.mBuffers[0];
                    if b.mNumberChannels != 1 || b.mData.is_null() || b.mDataByteSize == 0 {
                        return;
                    }
                    let samples = std::slice::from_raw_parts(
                        b.mData.cast::<f32>(),
                        b.mDataByteSize as usize / 4,
                    );
                    post(samples.to_vec());
                },
            );
            check(
                AudioDeviceCreateIOProcIDWithBlock(
                    NonNull::from(&mut stream.io),
                    stream.device,
                    None,
                    RcBlock::as_ptr(&block),
                ),
                "连接系统声音",
            )?;
        }
        Ok(stream)
    }
    pub fn play(&mut self) -> Result<()> {
        check(
            unsafe { AudioDeviceStart(self.device, self.io) },
            "启动系统录音",
        )?;
        self.running = true;
        Ok(())
    }
    pub fn pause(&mut self) -> Result<()> {
        if self.running {
            check(
                unsafe { AudioDeviceStop(self.device, self.io) },
                "结束系统录音",
            )?;
            self.running = false;
        }
        Ok(())
    }
}
impl Drop for Tap {
    fn drop(&mut self) {
        let _ = self.pause();
        unsafe {
            if self.io.is_some() {
                AudioDeviceDestroyIOProcID(self.device, self.io);
            }
            if self.device != 0 {
                AudioHardwareDestroyAggregateDevice(self.device);
            }
            if self.tap != 0 {
                AudioHardwareDestroyProcessTap(self.tap);
            }
        }
    }
}
