use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Clock {
    origin: Instant,
    pub paused: Arc<AtomicBool>,
    state: Arc<Mutex<(Option<Instant>, Duration)>>,
}
impl Default for Clock {
    fn default() -> Self {
        Self {
            origin: Instant::now(),
            paused: Default::default(),
            state: Default::default(),
        }
    }
}
impl Clock {
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }
    pub fn set(&self, pause: bool) {
        let mut s = self.state.lock().unwrap();
        if pause {
            s.0.get_or_insert_with(Instant::now);
        } else if let Some(since) = s.0.take() {
            s.1 += since.elapsed()
        }
        self.paused.store(pause, Ordering::Release);
    }
    pub fn elapsed(&self) -> f64 {
        let s = self.state.lock().unwrap();
        s.0.unwrap_or_else(Instant::now)
            .duration_since(self.origin)
            .saturating_sub(s.1)
            .as_secs_f64()
    }
}

#[derive(Default)]
pub struct PageDetector {
    saved: Option<Vec<u8>>,
    previous: Option<Vec<u8>>,
    last: Option<f64>,
}
impl PageDetector {
    pub fn accept(&mut self, img: &image::DynamicImage, at: f64) -> bool {
        let (x, y) = (
            (img.width() as f32 * 0.035) as u32,
            (img.height() as f32 * 0.09) as u32,
        );
        let frame = img
            .crop_imm(x, y, img.width() - 2 * x, img.height() - 2 * y)
            .resize_exact(160, 90, image::imageops::FilterType::Triangle)
            .to_luma8()
            .into_raw();
        let previous = self.previous.replace(frame.clone());
        let diff = |a: &[u8]| {
            a.iter()
                .zip(&frame)
                .filter(|(a, b)| a.abs_diff(**b) >= 18)
                .count() as f64
                / frame.len() as f64
        };
        if self.last.is_some_and(|t| at - t < 2.5)
            || previous.is_none_or(|p| diff(&p) >= 0.025)
            || self.saved.as_ref().is_some_and(|p| diff(p) < 0.065)
        {
            return false;
        }
        self.saved = Some(frame);
        self.last = Some(at);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saves_settled_slides_not_animation() {
        let mut d = PageDetector::default();
        let slide = |c| {
            image::DynamicImage::ImageLuma8(image::GrayImage::from_pixel(160, 90, image::Luma([c])))
        };
        for i in 0..5 {
            assert!(!d.accept(&slide(40 * i), i as f64));
        }
        assert!(d.accept(&slide(160), 5.));
        assert!(!d.accept(&slide(164), 9.));
        assert!(!d.accept(&slide(250), 10.));
        assert!(d.accept(&slide(250), 11.));
    }
    #[test]
    fn paused_clock_is_stable() {
        let clock = Clock::default();
        clock.set(true);
        let t = clock.elapsed();
        clock.set(true);
        assert_eq!(clock.elapsed(), t);
        clock.set(false);
        assert!(clock.elapsed() >= t)
    }
}
