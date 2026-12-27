pub use crate::screen::windows;
use crate::{minutes::pages::Page, model::*, Event};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::Duration,
};
#[derive(Clone)]
pub struct Window {
    pub handle: isize,
    pub hidden: bool,
    pub title: String,
    pub pid: u32,
    pub bundle: String,
    pub size: (f64, f64),
}

pub struct Capture {
    pub window: Window,
    pub stop: Arc<AtomicBool>,
    pub preview: Option<Photo>,
    pub waiting: bool,
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

pub enum Update {
    Waiting,
    Ready,
    Page(Photo),
    Revisit(String, f64),
}

// The index contains only low-resolution signatures. A new window (or resuming
// capture) starts from the meeting's existing photos, not an empty history.
#[derive(Default)]
struct Index {
    pages: Vec<(String, Page)>,
    current: Option<String>,
}
impl Index {
    fn observe(&mut self, img: &image::DynamicImage, time: f64) -> Option<Update> {
        let page = Page::new(img);
        if let Some((id, _)) = self.pages.iter().rev().find(|(_, old)| page.matches(old)) {
            if self.current.as_ref() == Some(id) {
                return None;
            }
            self.current = Some(id.clone());
            return Some(Update::Revisit(id.clone(), time));
        }
        let mut jpg = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 82)
            .encode_image(&img.thumbnail(1440, 1080))
            .ok()?;
        let id = id();
        self.current = Some(id.clone());
        self.pages.push((id.clone(), page));
        Some(Update::Page(Photo {
            id,
            time,
            jpeg: STANDARD.encode(jpg).into(),
        }))
    }
}
pub fn watch(
    w: Window,
    photos: Vec<Photo>,
    tx: Sender<Event>,
    clock: crate::session::Clock,
) -> Capture {
    let capture = Capture {
        window: w.clone(),
        stop: Default::default(),
        preview: None,
        waiting: false,
    };
    let stop = capture.stop.clone();
    std::thread::spawn(move || {
        let mut index = Index::default();
        for photo in photos {
            if stop.load(Ordering::Acquire) {
                return;
            }
            if let Some(img) = STANDARD
                .decode(photo.jpeg.as_bytes())
                .ok()
                .and_then(|b| image::load_from_memory(&b).ok())
            {
                index.pages.push((photo.id, Page::new(&img)));
            }
        }
        let mut detector = crate::session::PageDetector::default();
        let mut source = None;
        let mut missed = 0;
        let mut last = None;
        let emit = |frame| tx.send(Event::Captured(stop.clone(), frame)).is_ok();
        while !stop.load(Ordering::Acquire) {
            if clock.is_paused() {
                source = None;
                detector = Default::default();
                last = None;
                std::thread::sleep(Duration::from_millis(150));
                continue;
            }
            if source.is_none() && (missed == 0 || missed % 4 == 0) {
                source = crate::screen::Source::new(&w);
            }
            let frame = match source.as_ref().map(|s| s.latest()) {
                Some(Ok(frame)) => frame,
                _ => {
                    source = None;
                    None
                }
            };
            if let Some(frame) = frame {
                if missed >= 4 && !emit(Update::Ready) {
                    return;
                }
                missed = 0;
                // Static windows can stop sending callbacks. Sample the latest
                // image twice to settle it, then avoid copying unchanged pixels.
                if last.as_ref().is_none_or(|old| !Arc::ptr_eq(old, &frame)) {
                    let img = image::DynamicImage::ImageRgb8((*frame).clone());
                    let at = clock.elapsed();
                    if img.thumbnail(30, 20).to_luma8().iter().any(|v| *v > 20)
                        && detector.accept(&img, at)
                    {
                        last = Some(frame);
                        if let Some(update) = index.observe(&img, at) {
                            if !emit(update) {
                                return;
                            }
                        }
                    }
                }
            } else {
                missed += 1;
                if missed == 4 && !emit(Update::Waiting) {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(650));
        }
    });
    capture
}

impl crate::App {
    pub(crate) fn choose_window(&mut self, w: Option<Window>) {
        if self.stop.is_none() {
            self.window = w;
            return;
        }
        self.capture = None;
        if !self.stopping {
            if let Some(w) = w {
                self.capture = Some(watch(
                    w,
                    self.notes[0].photos.clone(),
                    self.tx.clone(),
                    self.clock.clone(),
                ));
            }
        }
    }
    pub(crate) fn capture_update(&mut self, token: Arc<AtomicBool>, update: Update) {
        let Some(c) = self
            .capture
            .as_mut()
            .filter(|c| Arc::ptr_eq(&token, &c.stop))
        else {
            return;
        };
        if self.stop.is_none() || self.stopping || self.clock.is_paused() {
            return;
        }
        let n = &mut self.notes[0];
        c.waiting = false;
        match update {
            Update::Ready => return,
            Update::Waiting => {
                c.waiting = true;
                return;
            }
            Update::Page(p) => {
                c.preview = Some(p.clone());
                n.photos.push(p);
            }
            Update::Revisit(id, at) => {
                let Some(p) = n.photos.iter().find(|p| p.id == id) else {
                    return;
                };
                c.preview = Some(p.clone());
                n.revisits.push(Revisit {
                    photo: id,
                    time: at,
                });
            }
        }
        self.dirty = true;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stopped_capture_cannot_append_late_frames() {
        let ctx = eframe::egui::Context::default();
        let mut app = crate::App::new(&ctx);
        app.notes = vec![Note::new("capture", "")];
        app.stop = Some(Default::default());
        let token = Arc::new(AtomicBool::new(false));
        app.capture = Some(Capture {
            window: Window {
                pid: 1,
                handle: 1,
                title: "演示".into(),
                size: (800., 600.),
                bundle: "sample".into(),
                hidden: true,
            },
            stop: token.clone(),
            preview: None,
            waiting: false,
        });
        let p = Photo {
            id: id(),
            time: 4.,
            jpeg: "a".into(),
        };
        app.capture_update(token.clone(), Update::Page(p.clone()));
        app.capture_update(token.clone(), Update::Revisit(p.id.clone(), 19.));
        assert!(app.notes[0]
            .revisit_context()
            .contains("00:00:19 再次讲解 00:00:04"));
        app.choose_window(None);
        assert!(token.load(Ordering::Acquire));
        app.capture_update(token, Update::Page(p));
        assert_eq!(app.notes[0].photos.len(), 1);
        assert_eq!(app.notes[0].revisits.len(), 1);
        assert!(app.stop.is_some());
        app.stop = None;
    }
    #[test]
    fn revisit_links_first_image_without_another_jpeg() {
        let mut idx = Index::default();
        let slide = |v| {
            image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(384, 216, |x, y| {
                image::Rgb([((x + y) % 4 * 60) as u8, v, 10])
            }))
        };
        let Some(Update::Page(first)) = idx.observe(&slide(10), 1.) else {
            panic!()
        };
        assert!(idx.observe(&slide(10), 2.).is_none());
        idx.observe(&slide(70), 4.).unwrap();
        idx.observe(&slide(180), 9.).unwrap();
        assert!(
            matches!(idx.observe(&slide(10),17.),Some(Update::Revisit(id,17.)) if id==first.id)
        );
        assert_eq!(idx.pages.len(), 3);
    }
}
