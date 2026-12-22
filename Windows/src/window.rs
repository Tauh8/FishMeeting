#[cfg(target_os = "macos")]
use crate::screen::capture;
#[cfg(target_os = "macos")]
pub use crate::screen::windows;
use crate::{model::*, Event};
use base64::{engine::general_purpose::STANDARD, Engine};
#[cfg(windows)]
use image::RgbImage;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::Duration,
};
#[cfg(windows)]
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn PrintWindow(window: HWND, dc: HDC, flags: u32) -> i32;
}
#[derive(Clone)]
pub struct Window {
    pub handle: isize,
    pub title: String,
    pub pid: u32,
    #[cfg(target_os = "macos")]
    pub bundle: String,
    #[cfg(target_os = "macos")]
    pub size: (f64, f64),
}
#[cfg(windows)]
impl Window {
    pub fn conference(&self) -> bool {
        let s = self.title.to_lowercase();
        [
            "腾讯会议",
            "zoom meeting",
            "飞书会议",
            "钉钉会议",
            "microsoft teams",
            "google meet",
            "meet - ",
            "webex",
            "在线课堂",
            "直播课堂",
            "雨课堂",
        ]
        .iter()
        .any(|t| s.contains(t))
            && !["首页", "登录", "下载", "设置", "回放", "帮助中心"]
                .iter()
                .any(|t| s.contains(t))
    }
}
#[cfg(windows)]
pub fn windows() -> Vec<Window> {
    unsafe extern "system" fn visit(w: HWND, ctx: LPARAM) -> i32 {
        let mut buf = [0u16; 512];
        let mut pid = 0;
        GetWindowThreadProcessId(w, &mut pid);
        if pid != std::process::id() && IsWindowVisible(w) != 0 && IsIconic(w) == 0 {
            let length = GetWindowTextW(w, buf.as_mut_ptr(), 512);
            if length > 0 {
                let out = &mut *(ctx as *mut Vec<Window>);
                out.push(Window {
                    handle: w as isize,
                    title: String::from_utf16_lossy(&buf[..length as usize]),
                    pid,
                });
            }
        }
        1
    }
    let mut out = vec![];
    unsafe {
        EnumWindows(Some(visit), &mut out as *mut _ as isize);
    }
    out
}
#[cfg(windows)]
fn capture(w: &Window) -> Option<RgbImage> {
    unsafe {
        let h = w.handle as HWND;
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let mut r = std::mem::zeroed();
        if pid != w.pid
            || IsWindowVisible(h) == 0
            || IsIconic(h) != 0
            || GetClientRect(h, &mut r) == 0
        {
            return None;
        }
        let (x, y) = (r.right, r.bottom);
        if x < 360 || y < 180 || x > 7680 || y > 4320 {
            return None;
        }
        let screen = GetDC(h);
        if screen.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, x, y);
        let old = SelectObject(dc, bmp);
        let ok = PrintWindow(h, dc, 3);
        SelectObject(dc, old);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = x;
        info.bmiHeader.biHeight = -y;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bytes = vec![0u8; (x * y * 4) as usize];
        let got = ok != 0
            && GetDIBits(
                dc,
                bmp,
                0,
                y as u32,
                bytes.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            ) == y;
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(h, screen);
        if !got {
            return None;
        }
        RgbImage::from_raw(
            x as u32,
            y as u32,
            bytes
                .chunks_exact(4)
                .flat_map(|p| [p[2], p[1], p[0]])
                .collect(),
        )
    }
}
pub fn watch(
    w: Window,
    key: String,
    stop: Arc<AtomicBool>,
    tx: Sender<Event>,
    #[cfg(target_os = "macos")] clock: crate::session::Clock,
) {
    std::thread::spawn(move || {
        #[cfg(windows)]
        let start = std::time::Instant::now();
        #[cfg(target_os = "macos")]
        let mut detector = crate::session::PageDetector::default();
        #[cfg(windows)]
        let mut prev = Vec::<u8>::new();
        let mut failures = 0;
        while !stop.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(if cfg!(windows) {
                3000
            } else {
                1000
            }));
            #[cfg(target_os = "macos")]
            if clock.is_paused() {
                detector = Default::default();
                continue;
            }
            if stop.load(Ordering::Acquire) {
                break;
            }
            let frame = capture(&w).map(image::DynamicImage::ImageRgb8);
            let frame =
                frame.filter(|img| img.thumbnail(30, 20).to_luma8().iter().any(|v| *v > 20));
            if let Some(img) = frame {
                failures = 0;
                #[cfg(target_os = "macos")]
                if clock.is_paused() || !detector.accept(&img, clock.elapsed()) {
                    continue;
                }
                #[cfg(windows)]
                {
                    let thumb = img
                        .resize_exact(80, 45, image::imageops::FilterType::Triangle)
                        .to_luma8()
                        .into_raw();
                    let diff = prev
                        .iter()
                        .zip(&thumb)
                        .filter(|(a, b)| a.abs_diff(**b) > 28)
                        .count();
                    if !prev.is_empty() && diff < 200 {
                        continue;
                    }
                    prev = thumb;
                }
                let mut jpg = vec![];
                if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 82)
                    .encode_image(&img.thumbnail(1440, 1080))
                    .is_ok()
                    && !stop.load(Ordering::Acquire)
                {
                    let _ = tx.send(Event::Photo(
                        key.clone(),
                        Photo {
                            id: id(),
                            #[cfg(target_os = "macos")]
                            time: clock.elapsed(),
                            #[cfg(windows)]
                            time: start.elapsed().as_secs_f64(),
                            #[cfg(target_os = "macos")]
                            jpeg: STANDARD.encode(jpg).into(),
                            #[cfg(windows)]
                            jpeg: STANDARD.encode(jpg),
                        },
                    ));
                }
            } else {
                failures += 1;
                if failures == 3 {
                    let _ = tx.send(Event::Notice("窗口暂时无法捕获，录音继续".into()));
                }
            }
        }
    });
}
