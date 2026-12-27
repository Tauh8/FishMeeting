//! Filter the worker's candidates only. A meeting can revisit a slide at any
//! time, and the same slide may be saved with different window chrome.
use super::*;
use image::{Rgb, RgbImage};

const W: u32 = 192;
const H: u32 = 108;
const BODY: std::ops::Range<u32> = 12..96;

pub(crate) struct Page {
    thumb: RgbImage,
    blank_left: bool,
    blank_right: bool,
}

fn difference(a: &Rgb<u8>, b: &Rgb<u8>) -> u8 {
    a.0.iter()
        .zip(b.0)
        .map(|(x, y)| x.abs_diff(y))
        .max()
        .unwrap()
}

impl Page {
    pub(crate) fn new(img: &image::DynamicImage) -> Self {
        let thumb = img.thumbnail_exact(W, H).to_rgb8();
        // An empty margin may replace the chat panel. Do not blindly crop
        // nonempty margins: a new column in a results table matters.
        let blank = |start: u32| {
            let bg = thumb.get_pixel(start + W / 10, H / 2);
            // Dark letterboxing is common when a meeting panel closes.
            // A white area that later fills with data is part of the slide.
            if bg.0.iter().any(|v| *v > 48) {
                return false;
            }
            BODY.clone()
                .map(|y| {
                    (start..start + W / 5)
                        .filter(|&x| difference(thumb.get_pixel(x, y), bg) > 10)
                        .count()
                })
                .sum::<usize>()
                < 32
        };
        Self {
            blank_left: blank(2),
            blank_right: blank(W - W / 5 - 2),
            thumb,
        }
    }
    pub(crate) fn matches(&self, other: &Self) -> bool {
        let left = if self.blank_left != other.blank_left {
            W / 3
        } else {
            2
        };
        let right = if self.blank_right != other.blank_right {
            W * 2 / 3
        } else {
            W - 2
        };
        if right - left < W / 2 {
            return false;
        }
        let mut total = 0usize;
        let mut changed = 0usize;
        let mut detail = 0;
        let mut tiles = [0u8; (W / 8 * H.div_ceil(8)) as usize];
        let area = (right - left) as usize * BODY.len();
        for y in BODY {
            for x in left..right {
                let a = self.thumb.get_pixel(x, y);
                let b = other.thumb.get_pixel(x, y);
                let d = difference(a, b);
                total += usize::from(d);
                if d > 16 {
                    changed += 1;
                    let tile = &mut tiles[(y / 8 * (W / 8) + x / 8) as usize];
                    *tile += 1;
                    if changed * 200 > area || *tile > 24 {
                        return false;
                    }
                }
                if difference(a, self.thumb.get_pixel(x - 1, y)) > 18 {
                    detail += 1;
                }
            }
        }
        // Avoid matching two mostly blank frames on the basis of background alone.
        total < area * 2 && (detail > 70 || self.thumb == other.thumb)
    }
}

pub(super) fn distinct(photos: &mut Vec<Photo>, previous: &[Photo]) {
    if photos.len() + previous.len() < 2 {
        return;
    }
    let mut seen = Vec::new();
    let mut insert = |p: &Photo| {
        // Let normal upload handling report malformed images when enabled.
        let Ok(img) = slides::decode(p) else {
            return true;
        };
        let page = Page::new(&img);
        if seen.iter().any(|old| page.matches(old)) {
            return false;
        }
        seen.push(page);
        true
    };
    for p in previous {
        insert(p);
    }
    photos.retain(insert);
}
#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};

    // All frames share a text-heavy body and a toolbar. Vary a single cell,
    // or change only the dark side panel and controls.
    fn frame(at: f64, panel: bool, edit: bool) -> Photo {
        let img = RgbImage::from_fn(W * 4, H * 4, |x, y| {
            let (x, y) = (x / 4, y / 4);
            let shade = if panel && (x >= W * 3 / 4 || y > H - 9) {
                0
            } else if edit && (80..92).contains(&x) && (56..63).contains(&y) {
                120
            } else if x < W * 3 / 4 && y % 5 == 0 && x % 9 < 6 {
                30
            } else {
                250
            };
            Rgb([shade; 3])
        });
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 86)
            .encode_image(&img)
            .unwrap();
        Photo {
            id: stamp(at),
            time: at,
            jpeg: STANDARD.encode(bytes).into(),
        }
    }
    #[test]
    fn revisits_ignore_chrome_but_keep_changed_cells_and_archive() {
        let mut n = Note::new("", "");
        n.photos = vec![
            frame(0., false, false),
            frame(80., false, true),
            frame(410., true, false),
            frame(412., false, true),
        ];
        let mut worker = n.clone();
        window(&mut worker, Lane::Final, 0.);
        assert_eq!(
            worker.photos.iter().map(|p| p.time).collect::<Vec<_>>(),
            [0., 80.]
        );
        assert_eq!(n.photos.len(), 4);
        let allowed = worker.photos.iter().map(|p| p.id.clone()).collect();
        let data = json!({"points":[{"text":"原图","slide":"00:00:00"},{"text":"重复","slide":"00:06:50"},{"text":"修改版","slide":"00:01:20"}]});
        apply(&mut n, &data, &allowed, false).unwrap();
        assert_eq!(n.points.iter().filter(|p| p.photo.is_some()).count(), 2);
        assert!(n.points[1].photo.is_none());
        assert_eq!(n.photos.len(), 4);
    }
    #[test]
    fn previous_live_illustrations_do_not_return_when_panels_toggle() {
        let mut n = Note::new("", "");
        n.photos = vec![
            frame(1., false, false),
            frame(40., true, false),
            frame(60., false, true),
        ];
        n.points.push(Point {
            photo: Some(n.photos[0].id.clone()),
            ..Default::default()
        });
        n.lines.push(Line {
            id: id(),
            text: "表格".into(),
            start: 40.,
            end: 90.,
            speaker: "甲".into(),
            words: Default::default(),
        });
        window(&mut n, Lane::Slow, 30.);
        assert_eq!(n.photos.len(), 1);
        assert_eq!(n.photos[0].time, 60.);
    }
}
