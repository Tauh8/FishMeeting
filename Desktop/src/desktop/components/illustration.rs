use super::*;

/// Draw at point size, so strokes stay sharp across Retina and Windows scaling.
#[derive(Clone, Copy)]
pub(in crate::desktop) enum Art {
    Recording,
    Slides,
    Chat,
    Notes,
    Checklist,
    Lookup,
    Words,
    Inbox,
    Voice,
    Invite,
    Services,
}

const OUTLINE: Color32 = Color32::from_rgb(188, 207, 240);
const RULE: Color32 = Color32::from_rgb(184, 202, 232);
const HIGHLIGHT: Color32 = Color32::from_rgb(198, 219, 255);
const PEN: Color32 = Color32::from_rgb(52, 104, 205);

impl Art {
    pub(in crate::desktop) fn draw(self, ui: &Ui, at: Pos2, width: f32) {
        let s = width / 72.;
        let painter = ui.painter();
        let p = |x, y| at + vec2(x - 36., y - 27.) * s;
        let rect = |x, y, w, h, radius: f32, fill, stroke| {
            painter.rect(
                Rect::from_min_size(p(x, y), vec2(w, h) * s),
                (radius * s).round() as u8,
                fill,
                Stroke::new(s.max(1.), stroke),
                egui::StrokeKind::Inside,
            );
        };
        let bar = |x, y, w, color| rect(x, y, w, 2.5, 1.25, color, CLEAR);
        let path = |pts: &[(f32, f32)]| {
            painter.add(egui::Shape::line(
                pts.iter().map(|&(x, y)| p(x, y)).collect(),
                Stroke::new((1.9 * s).max(1.3), ACCENT),
            ));
        };
        let wave = |x: f32, y: f32| {
            for (i, h) in [7., 14., 23., 12., 19., 9., 5.].into_iter().enumerate() {
                rect(
                    x + 5. * i as f32,
                    y - h * 0.5,
                    2.5,
                    h,
                    1.25,
                    if i == 2 { ACCENT } else { PEN },
                    CLEAR,
                );
            }
        };
        match self {
            Self::Voice => {
                rect(1., 2., 70., 50., 8., WHITE, OUTLINE);
                painter.circle_filled(p(20., 20.), 7. * s, HIGHLIGHT);
                rect(9., 30., 22., 10., 5., HIGHLIGHT, CLEAR);
                for (i, h) in [9., 19., 31., 14., 23., 7.].into_iter().enumerate() {
                    rect(
                        37. + 4.7 * i as f32,
                        27. - h / 2.,
                        2.5,
                        h,
                        1.25,
                        if i == 2 { ACCENT } else { PEN },
                        CLEAR,
                    );
                }
            }
            Self::Recording => {
                rect(1., 2., 70., 50., 8., WHITE, OUTLINE);
                rect(9., 10., 54., 29., 5., PALE, CLEAR);
                wave(20., 24.);
                bar(10., 44., 51., RULE);
                bar(10., 44., 22., PEN);
                painter.circle_filled(p(32., 45.), 3. * s, ACCENT);
            }
            Self::Slides => {
                rect(2., 1., 58., 41., 6., WHITE, OUTLINE);
                rect(11., 10., 59., 43., 6., WHITE, OUTLINE);
                bar(19., 17., 22., RULE);
                for (i, h) in [8., 15., 11., 21.].into_iter().enumerate() {
                    rect(
                        20. + 11. * i as f32,
                        44. - h,
                        7.,
                        h,
                        1.5,
                        if i == 3 { PEN } else { HIGHLIGHT },
                        CLEAR,
                    );
                }
                bar(18., 44., 45., RULE);
            }
            Self::Chat => {
                rect(1., 2., 53., 34., 8., WHITE, OUTLINE);
                bar(10., 11., 33., RULE);
                bar(10., 19., 22., RULE);
                rect(22., 24., 49., 25., 8., HIGHLIGHT, CLEAR);
                painter.add(egui::Shape::convex_polygon(
                    vec![p(52., 46.), p(63., 53.), p(61., 44.)],
                    HIGHLIGHT,
                    Stroke::NONE,
                ));
                for x in [38., 47., 56.] {
                    painter.circle_filled(p(x, 36.), 2. * s, ACCENT);
                }
            }
            Self::Checklist => {
                rect(3., 1., 66., 52., 8., WHITE, OUTLINE);
                for (i, y) in [10., 23., 36.].into_iter().enumerate() {
                    rect(
                        13.,
                        y,
                        8.,
                        8.,
                        2.,
                        if i == 0 { HIGHLIGHT } else { WHITE },
                        OUTLINE,
                    );
                    bar(
                        27.,
                        y + 3.,
                        if i == 2 { 21. } else { 30. },
                        if i == 0 { PEN } else { RULE },
                    );
                }
                path(&[(14., 13.), (17., 16.), (23., 9.)]);
            }
            Self::Lookup => {
                rect(2., 3., 60., 44., 7., WHITE, OUTLINE);
                for (y, w) in [(13., 37.), (22., 21.), (31., 17.)] {
                    bar(12., y, w, RULE);
                }
                painter.circle(p(49., 32.), 12. * s, PALE, Stroke::new(2. * s, PEN));
                path(&[(57., 41.), (68., 52.)]);
            }
            Self::Notes | Self::Words => {
                rect(1., 1., 70., 52., 7., WHITE, OUTLINE);
                for (y, w) in [(12., 39.), (32., 50.), (39., 26.)] {
                    bar(11., y, w, RULE);
                }
                rect(9., 19., 39., 10., 2., HIGHLIGHT, CLEAR);
                bar(12., 23., 29., PEN);
                if matches!(self, Self::Words) {
                    path(&[(44., 17.), (48., 18.), (48., 30.), (44., 31.)]);
                    path(&[(52., 17.), (48., 18.), (48., 30.), (52., 31.)]);
                } else {
                    path(&[(51., 22.), (55., 26.), (63., 16.)]);
                }
            }
            Self::Inbox => {
                rect(12., 3., 48., 39., 5., WHITE, OUTLINE);
                bar(21., 12., 26., RULE);
                bar(21., 20., 18., PEN);
                rect(2., 29., 68., 21., 6., WHITE, OUTLINE);
                rect(25., 28., 22., 9., 4., HIGHLIGHT, CLEAR);
                bar(29., 30., 14., PEN);
            }
            Self::Invite => {
                rect(1., 4., 70., 46., 8., WHITE, OUTLINE);
                path(&[(5., 10.), (36., 31.), (67., 10.)]);
                painter.circle_filled(p(36., 30.), 10. * s, HIGHLIGHT);
                path(&[(31., 29.), (35., 33.), (42., 26.)]);
            }
            Self::Services => {
                rect(1., 2., 70., 50., 7., WHITE, OUTLINE);
                for (x, y) in [(25., 14.), (48., 27.), (33., 40.)] {
                    bar(11., y - 1., 50., RULE);
                    painter.circle_filled(p(x, y), 5. * s, HIGHLIGHT);
                    painter.circle_filled(p(x, y), 2.5 * s, ACCENT);
                }
            }
        }
    }
}

/// Reserve the text first. Short panels can omit the illustration without hiding instructions.
pub(in crate::desktop) fn empty_state(ui: &Ui, r: Rect, art: Art, title: &str, hint: &str) {
    if !ui.is_rect_visible(r) {
        return;
    }
    let small = r.height() < 128.;
    let title_y = r.center().y
        + if r.height() < 84. {
            -10.
        } else if small {
            9.
        } else {
            23.
        };
    let icon_w = if small { 42. } else { 72. };
    if r.height() >= 84. {
        art.draw(
            ui,
            pos2(r.center().x, title_y - if small { 35. } else { 55. }),
            icon_w,
        );
    }
    let mid = pos2(r.center().x, title_y);
    center(ui, mid, title, if small { 14. } else { 16. }, true, INK);
    if !hint.is_empty() {
        let text = ui.painter().layout(
            hint.to_owned(),
            font(if small { 12. } else { 13.5 }, false),
            MUTED,
            (r.width() - 18.).max(1.),
        );
        let pos = mid + vec2(-text.size().x / 2., if small { 13. } else { 17. });
        ui.painter().with_clip_rect(r).galley(pos, text, MUTED);
    }
}

pub(in crate::desktop) fn placeholder(ui: &mut Ui, art: Art, title: &str, hint: &str) {
    let h = ui.available_height().clamp(122., 408.);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), egui::Sense::hover());
    empty_state(ui, r, art, title, hint);
}
