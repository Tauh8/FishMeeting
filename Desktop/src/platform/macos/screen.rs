use crate::window::Window;
use block2::RcBlock;
use image::RgbImage;
use objc2::{rc::autoreleasepool, AnyThread};
#[cfg(test)]
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::NSError;
use objc2_screen_capture_kit::*;
use std::{sync::mpsc, time::Duration};

pub fn permitted() -> bool {
    CGPreflightScreenCaptureAccess()
}

pub fn request() {
    if !CGRequestScreenCaptureAccess() {
        let _ = std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
            .spawn();
    }
}

fn query<T: Send + 'static>(
    f: impl Fn(&SCShareableContent) -> T + Send + Sync + 'static,
) -> Option<T> {
    if !permitted() {
        return None;
    }
    let (tx, rx) = mpsc::sync_channel(1);
    autoreleasepool(|_| unsafe {
        let done = RcBlock::new(move |content: *mut SCShareableContent, _: *mut NSError| {
            let _ = tx.try_send(content.as_ref().map(&f));
        });
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(true,false,&done);
    });
    rx.recv_timeout(Duration::from_secs(3)).ok().flatten()
}

pub fn windows() -> Vec<Window> {
    query(|content| unsafe {
        content
            .windows()
            .iter()
            .filter_map(|w| {
                let app = w.owningApplication()?;
                let pid = app.processID() as u32;
                let size = w.frame().size;
                if pid == std::process::id()
                    || w.windowLayer() != 0
                    || size.width < 300.
                    || size.height < 150.
                {
                    return None;
                }
                let owner = app.applicationName().to_string();
                let title = w.title().map(|s| s.to_string()).unwrap_or_default();
                let title = if title.trim().is_empty() || title == owner {
                    owner
                } else {
                    format!("{owner} · {title}")
                };
                Some(Window {
                    hidden: !w.isOnScreen(),
                    handle: w.windowID() as isize,
                    bundle: app.bundleIdentifier().to_string().to_lowercase(),
                    size: (size.width, size.height),
                    pid,
                    title,
                })
            })
            .collect()
    })
    .unwrap_or_default()
}

use objc2::{define_class, msg_send, rc::Retained, runtime::ProtocolObject, DefinedClass};
use objc2_core_foundation::CFDictionary;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::*;
use objc2_foundation::{NSNumber, NSObject, NSObjectProtocol};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

#[derive(Default)]
struct Feed {
    latest: Mutex<Option<Arc<RgbImage>>>,
    ended: AtomicBool,
}

define_class!(
    // SAFETY: ordinary NSObject with thread-safe Rust state, used only by SCStream.
    #[unsafe(super = NSObject)]
    #[name = "FishMeetingSlideFrames"]
    #[ivars = Arc<Feed>]
    struct SlideFrames;
    unsafe impl NSObjectProtocol for SlideFrames {}
    unsafe impl SCStreamDelegate for SlideFrames {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn stream_did_stop_with_error(&self, _: &SCStream, _: &NSError) {
            self.ivars().ended.store(true, Ordering::Release);
        }
    }
    unsafe impl SCStreamOutput for SlideFrames {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn stream_did_output_sample_buffer_of_type(&self, _: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind == SCStreamOutputType::Screen {
                if !sample.is_valid(){return;}
                let Some(status)=frame_status(sample) else{return;};
                if status==SCFrameStatus::Suspended || status==SCFrameStatus::Blank {
                    if let Ok(mut slot)=self.ivars().latest.lock(){*slot=None;}
                    return;
                }
                if status==SCFrameStatus::Stopped{
                    self.ivars().ended.store(true,Ordering::Release);
                    return;
                }
                if status!=SCFrameStatus::Complete{return;}
                if let Some(frame) = frame(sample) {
                    if let Ok(mut slot) = self.ivars().latest.lock() {
                        *slot = Some(Arc::new(frame));
                    }
                }
            }
        }
    }
);

// SAFETY: the delegate receives SCStream screen samples. Their attachment dictionaries
// and BGRA rows are only borrowed while the sample and its read lock are alive.
unsafe fn frame_status(sample: &CMSampleBuffer) -> Option<SCFrameStatus> {
    let attachments = sample.sample_attachments_array(false)?;
    if attachments.count() == 0 {
        return None;
    }
    let dict = attachments
        .value_at_index(0)
        .cast::<CFDictionary>()
        .as_ref()?;
    let key = (SCStreamFrameInfoStatus as *const SCStreamFrameInfo).cast();
    let status = dict.value(key).cast::<NSNumber>().as_ref()?;
    Some(SCFrameStatus(status.integerValue()))
}
unsafe fn frame(sample: &CMSampleBuffer) -> Option<RgbImage> {
    let buf = sample.image_buffer()?;
    let (w, h, stride) = (
        CVPixelBufferGetWidth(&buf),
        CVPixelBufferGetHeight(&buf),
        CVPixelBufferGetBytesPerRow(&buf),
    );
    if !(1..=4096).contains(&w)
        || !(1..=4096).contains(&h)
        || !(4 * w..=65536).contains(&stride)
        || CVPixelBufferGetPixelFormatType(&buf) != kCVPixelFormatType_32BGRA
        || CVPixelBufferLockBaseAddress(&buf, CVPixelBufferLockFlags::ReadOnly) != 0
    {
        return None;
    }
    let ptr = CVPixelBufferGetBaseAddress(&buf).cast::<u8>();
    let mut bytes = Vec::with_capacity(3 * w * h);
    if !ptr.is_null() {
        for y in 0..h {
            let row = std::slice::from_raw_parts(ptr.add(y * stride), 4 * w);
            for px in row.chunks_exact(4) {
                bytes.extend_from_slice(&[px[2], px[1], px[0]]);
            }
        }
    }
    CVPixelBufferUnlockBaseAddress(&buf, CVPixelBufferLockFlags::ReadOnly);
    RgbImage::from_raw(w as u32, h as u32, bytes)
}

// A retained SCWindow is an immutable snapshot. Move it once from the
// shareable content callback to the worker that owns the entire stream.
struct Selected(Retained<SCWindow>);
unsafe impl Send for Selected {}
pub struct Source {
    stream: Retained<SCStream>,
    output: Retained<SlideFrames>,
}
impl Source {
    pub fn new(w: &Window) -> Option<Self> {
        let (id, pid) = (w.handle as u32, w.pid);
        let selected = query(move |content| unsafe {
            content
                .windows()
                .iter()
                .find(|w| {
                    w.windowID() == id
                        && w.owningApplication()
                            .is_some_and(|a| a.processID() as u32 == pid)
                })
                .map(Selected)
        })??;
        autoreleasepool(|_| unsafe {
            let filter = SCContentFilter::initWithDesktopIndependentWindow(
                SCContentFilter::alloc(),
                &selected.0,
            );
            let size = selected.0.frame().size;
            if size.width < 160. || size.height < 90. {
                return None;
            }
            let config = SCStreamConfiguration::new();
            let ratio = (1600. / size.width).min(1200. / size.height).min(2.);
            config.setWidth((size.width * ratio) as usize);
            config.setHeight((size.height * ratio) as usize);
            config.setMinimumFrameInterval(CMTime::new(1, 2));
            config.setPixelFormat(kCVPixelFormatType_32BGRA);
            config.setQueueDepth(3);
            config.setShowsCursor(false);
            config.setCapturesAudio(false);
            config.setIgnoreShadowsSingleWindow(true);
            config.setPreservesAspectRatio(true);
            let state = Arc::new(Feed::default());
            let obj = SlideFrames::alloc().set_ivars(state.clone());
            let output: Retained<SlideFrames> = msg_send![super(obj), init];
            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &config,
                Some(ProtocolObject::from_ref(&*output)),
            );
            let queue = dispatch2::DispatchQueue::new("fishmeeting.slides", None);
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&*output),
                    SCStreamOutputType::Screen,
                    Some(&queue),
                )
                .ok()?;
            let done = RcBlock::new(move |error: *mut NSError| {
                if !error.is_null() {
                    state.ended.store(true, Ordering::Release);
                }
            });
            stream.startCaptureWithCompletionHandler(Some(&done));
            Some(Self { stream, output })
        })
    }
    pub fn latest(&self) -> Result<Option<Arc<RgbImage>>, ()> {
        let state = self.output.ivars();
        if state.ended.load(Ordering::Acquire) {
            return Err(());
        }
        Ok(state.latest.lock().map_err(|_| ())?.clone())
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        autoreleasepool(|_| unsafe { self.stream.stopCaptureWithCompletionHandler(None) });
    }
}

#[cfg(test)]
pub fn rgba(image: &CGImage) -> Option<(usize, usize, Vec<u8>)> {
    let (w, h) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let mut pixels = vec![0u8; w * h * 4];
    let space = CGColorSpace::new_device_rgb()?;
    // Draw in a known RGBA layout regardless of the source display profile and row stride.
    let ctx = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            w,
            h,
            8,
            w * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0,
        )?
    };
    CGContext::draw_image(
        Some(&ctx),
        CGRect::new(CGPoint::new(0., 0.), CGSize::new(w as f64, h as f64)),
        Some(image),
    );
    drop(ctx);
    Some((w, h, pixels))
}
#[cfg(test)]
fn rgb(image: &CGImage) -> Option<RgbImage> {
    let (w, h, pixels) = rgba(image)?;
    RgbImage::from_raw(
        w as u32,
        h as u32,
        pixels
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_converts_rgba_without_channel_swaps() {
        let mut rgba = [196u8, 40, 87, 255].repeat(8);
        let space = CGColorSpace::new_device_rgb().unwrap();
        let ctx = unsafe {
            CGBitmapContextCreate(
                rgba.as_mut_ptr().cast(),
                4,
                2,
                8,
                16,
                Some(&space),
                CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0,
            )
            .unwrap()
        };
        let image = CGBitmapContextCreateImage(Some(&ctx)).unwrap();
        let converted = rgb(&image).unwrap();
        assert_eq!(converted.dimensions(), (4, 2));
        assert_eq!(converted.get_pixel(1, 1).0, [196, 40, 87]);
    }
}
