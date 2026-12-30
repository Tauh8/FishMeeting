use crate::window::Window;
use image::RgbImage;
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
#[link(name = "user32")]
extern "system" {
    fn PrintWindow(window: HWND, dc: HDC, flags: u32) -> i32;
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(
        hwnd: HWND,
        attribute: u32,
        value: *mut std::ffi::c_void,
        size: u32,
    ) -> i32;
}
unsafe fn is_cloaked(w: HWND) -> bool {
    const DWMWA_CLOAKED: u32 = 14;
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(
        w,
        DWMWA_CLOAKED,
        (&mut cloaked as *mut u32).cast(),
        std::mem::size_of::<u32>() as u32,
    ) == 0
        && cloaked != 0
}
pub fn windows() -> Vec<Window> {
    unsafe extern "system" fn visit(w: HWND, ctx: LPARAM) -> i32 {
        let mut buf = [0u16; 512];
        let mut pid = 0;
        GetWindowThreadProcessId(w, &mut pid);
        if pid != std::process::id() && IsWindowVisible(w) != 0 && !is_cloaked(w) {
            let length = GetWindowTextW(w, buf.as_mut_ptr(), 512);
            if length > 0 {
                let out = &mut *(ctx as *mut Vec<Window>);
                let mut r = std::mem::zeroed();
                if GetClientRect(w, &mut r) == 0 || r.right < 160 || r.bottom < 90 {
                    return 1;
                }
                let exe = super::activity::process(pid);
                let bundle = crate::detection::application_id(&exe).to_owned();
                let name = exe.trim_end_matches(".exe");
                out.push(Window {
                    hidden: IsIconic(w) != 0,
                    handle: w as isize,
                    title: format!(
                        "{} · {}",
                        name,
                        String::from_utf16_lossy(&buf[..length as usize])
                    ),
                    bundle,
                    size: (r.right as f64, r.bottom as f64),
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

pub fn capture(w: &Window) -> Option<RgbImage> {
    unsafe {
        let h = w.handle as HWND;
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let mut r = std::mem::zeroed();
        if pid != w.pid
            || IsWindowVisible(h) == 0
            || IsIconic(h) != 0
            || is_cloaked(h)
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
pub fn permitted() -> bool {
    true
}
pub fn request() {
    super::privacy()
}

pub struct Source(Window);
impl Source {
    pub fn new(w: &Window) -> Option<Self> {
        Some(Self(w.clone()))
    }
    pub fn latest(&self) -> Result<Option<std::sync::Arc<RgbImage>>, ()> {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(self.0.handle as HWND, &mut pid);
            if pid != self.0.pid {
                return Err(());
            }
        }
        Ok(capture(&self.0).map(std::sync::Arc::new))
    }
}
