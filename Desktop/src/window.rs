use crate::screen::capture;

pub use crate::screen::windows;
use crate::{model::*, Event};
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
    pub title: String,
    pub pid: u32,

    pub bundle: String,

    pub size: (f64, f64),
}
pub fn watch(
    w: Window,
    key: String,
    stop: Arc<AtomicBool>,
    tx: Sender<Event>,
    clock: crate::session::Clock,
) {
    std::thread::spawn(move || {
        let mut detector = crate::session::PageDetector::default();
        let mut failures = 0;
        while !stop.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(1000));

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

                if clock.is_paused() || !detector.accept(&img, clock.elapsed()) {
                    continue;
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

                            time: clock.elapsed(),

                            jpeg: STANDARD.encode(jpg).into(),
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
