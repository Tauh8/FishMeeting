use crate::window::Window;
use block2::RcBlock;
use image::RgbImage;
use objc2::{rc::autoreleasepool, AnyThread};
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
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(true,true,&done);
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

pub fn capture(w: &Window) -> Option<RgbImage> {
    let (tx, rx) = mpsc::sync_channel(1);
    let (id, pid) = (w.handle as u32, w.pid);
    query(move |content| unsafe {
        let window = content.windows().iter().find(|w| {
            w.windowID() == id
                && w.owningApplication()
                    .is_some_and(|a| a.processID() as u32 == pid)
        })?;
        let filter =
            SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window);
        let size = window.frame().size;
        if size.width < 200. || size.height < 100. {
            return None;
        }
        let config = SCStreamConfiguration::new();
        let ratio = (1600. / size.width).min(1200. / size.height).min(2.);
        config.setWidth((size.width * ratio) as usize);
        config.setHeight((size.height * ratio) as usize);
        config.setShowsCursor(false);
        config.setIgnoreShadowsSingleWindow(true);
        let sender = tx.clone();
        let done = RcBlock::new(move |image: *mut CGImage, _: *mut NSError| {
            let _ = sender.try_send(image.as_ref().and_then(rgb));
        });
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&done),
        );
        Some(())
    })??;
    rx.recv_timeout(Duration::from_secs(3)).ok().flatten()
}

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
