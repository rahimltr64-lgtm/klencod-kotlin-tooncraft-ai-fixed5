//! The quick guides: a card over the editor the first time a feature is met, a page or a few of
//! our own words and an animated picture of our own, with Skip, page dots and Next / Done. Each
//! shows once (kept with the settings) until Settings › Info › Reset All Quick Guides: the editor's
//! the first time it opens, the effects' at the first effect added, the parallax one at the first
//! Parallax, the pixel layers' the first time the transform tool moves a pixel layer itself; the IK
//! feedback loop's only from the bone card's warning.

use crate::alert::Bounds;
use crate::chrome::{self, Theme};
use crate::{Session, State};

/// The guides, and the bit each keeps once shown (the IK loop's none: it shows when asked).
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum QuickGuide {
    Editor,
    Effects,
    PixelLayer,
    Parallax,
    IkLoop,
}

impl QuickGuide {
    pub fn bit(self) -> u64 {
        match self {
            QuickGuide::Editor => 1,
            QuickGuide::Effects => 2,
            QuickGuide::PixelLayer => 4,
            QuickGuide::Parallax => 8,
            QuickGuide::IkLoop => 0,
        }
    }

    /// The words of each page: its caption, title and text.
    fn pages(self) -> &'static [(&'static str, &'static str, &'static str)] {
        match self {
            QuickGuide::Editor => {
                &[("Overview", "Tools", ""), ("Overview", "Timeline", ""), ("Overview", "Actions", "")]
            }
            QuickGuide::Effects => &[
                (
                    "Quick Guide",
                    "Effects",
                    "Effects show on the canvas while the FX button in the timeline is lit. Tap it to see the drawing without them.",
                ),
                (
                    "Quick Guide",
                    "Effects",
                    "Drawing tools turn effects off while you work, so what you paint is what you see; the transform tool brings them back.",
                ),
            ],
            QuickGuide::PixelLayer => &[
                (
                    "Quick Guide",
                    "Moving Pixel Layers",
                    "Moving, turning or scaling a pixel layer changes where the whole layer sits. Its pixels stay as they were drawn.",
                ),
                (
                    "Quick Guide",
                    "Moving Pixel Layers",
                    "To change the pixels themselves, select an area first, then move, turn or scale the selection.",
                ),
                (
                    "Tip",
                    "Moving Pixel Layers",
                    "Tap the transform tool a second time to select everything on the layer.",
                ),
            ],
            QuickGuide::Parallax => &[(
                "Quick Guide",
                "Parallax",
                "Layers follow the camera by their depth: at 0 % they stay on the canvas, at 100 % they travel with the camera, in between they lag behind.",
            )],
            QuickGuide::IkLoop => &[(
                "Quick Guide",
                "IK Feedback Loop",
                "A bone chain is pulling on its own IK target. Move the target out of the chain, or let it ignore IK.",
            )],
        }
    }

    /// The picture's box: 400 × 300, or 560 × 300 for the wide pictures.
    fn picture_size(self) -> (f32, f32) {
        match self {
            QuickGuide::Parallax | QuickGuide::IkLoop => (560.0, 300.0),
            _ => (400.0, 300.0),
        }
    }
}

/// The card: its size (alone over the editor; 20 shorter over another card), corners, the
/// caption's, title's and text's boxes (from its top left), the buttons (from its bottom) and the
/// dots.
pub const CARD_WIDTH: f32 = 618.0;
pub const CARD_HEIGHT: f32 = 514.0;
pub const STACKED_CARD_HEIGHT: f32 = 494.0;
pub const CARD_RADIUS: f32 = 10.0;
pub const INSET: f32 = 29.0;
pub const CAPTION_TOP: f32 = 22.0;
pub const CAPTION_HEIGHT: f32 = 18.0;
pub const TITLE_TOP: f32 = 40.0;
pub const TITLE_HEIGHT: f32 = 48.0;
pub const TEXT_TOP: f32 = 100.0;
pub const TEXT_HEIGHT: f32 = 75.0;
pub const BUTTON_WIDTH: f32 = 100.0;
pub const BUTTON_HEIGHT: f32 = 30.0;
pub const BUTTON_BOTTOM: f32 = 17.0;
pub const DOT: f32 = 11.0;
pub const DOT_PITCH: f32 = 18.0;
/// A picture wider than this share of the card is shrunk to it.
pub const PICTURE_SHARE: f32 = 0.9;
/// The type: the interface font sized to the measured capitals of semibold 15 and 40, medium 18
/// and the buttons' regular 18.
pub const CAPTION_SIZE: f32 = 14.5;
pub const TITLE_SIZE: f32 = 38.75;
pub const TEXT_SIZE: f32 = 17.5;
pub const BUTTON_SIZE: f32 = 17.5;
/// Black's opacity over the editor behind the card.
pub const DIM: f32 = 0.48;
/// A card under another: drawn this much smaller (583 of 618 wide), its top this far above the
/// front card's, darkened by black at this opacity (#191919 measured #131313).
pub const BEHIND_SCALE: f32 = 583.0 / 618.0;
pub const BEHIND_RISE: f32 = 18.0;
pub const BEHIND_DARKEN: f32 = 0.24;
/// The least room kept round the card on every side: on a screen too short or too narrow for the
/// card and this round it, the card and everything on it are scaled down together to fit.
pub const CARD_MARGIN: f32 = crate::alert::ALERT_MARGIN;

/// How much the card is scaled on a screen `width` × `height`: 1 where it fits with
/// [`CARD_MARGIN`] round it, else as much as keeps it within that.
pub fn card_scale(width: f32, height: f32) -> f32 {
    scale_for(width, height, CARD_HEIGHT)
}

/// [`card_scale`] for a card `card_height` tall.
fn scale_for(width: f32, height: f32, card_height: f32) -> f32 {
    let room = |side: f32, card: f32| if side.is_finite() { (side - 2.0 * CARD_MARGIN) / card } else { 1.0 };
    room(width, CARD_WIDTH).min(room(height, card_height)).clamp(0.05, 1.0)
}

/// One shape of a picture, in the picture's box (before it is scaled to the card).
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum GuideShape {
    /// A box, filled, with corners.
    Rect { x: f32, y: f32, width: f32, height: f32, radius: f32, colour: u32, alpha: f32 },
    /// An ellipse in a box, filled.
    Ellipse { x: f32, y: f32, width: f32, height: f32, colour: u32, alpha: f32 },
    /// A line through points (closed or not), stroked; dashed when `dash` > 0 (on and off as long).
    Line { points: Vec<f32>, width: f32, colour: u32, alpha: f32, closed: bool, dash: f32 },
    /// A skyline filled down to its base: its first and last points on the base, the others over
    /// it, left to right (filled as the strips under each step).
    Skyline { points: Vec<f32>, colour: u32, alpha: f32 },
    /// Text, its left at `x` and its capitals' middle at `y`.
    Label { x: f32, y: f32, size: f32, text: String, colour: u32, alpha: f32 },
}

/// The card as both interfaces draw it (screen units from the top left).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct QuickGuideView {
    pub guide: QuickGuide,
    pub card: Bounds,
    pub radius: f32,
    pub fill: u32,
    pub dim: f32,
    pub caption: String,
    pub title: String,
    pub text: String,
    pub caption_box: Bounds,
    pub title_box: Bounds,
    pub text_box: Bounds,
    pub caption_size: f32,
    pub title_size: f32,
    pub text_size: f32,
    pub button_size: f32,
    pub foreground: u32,
    pub text_colour: u32,
    pub button_colour: u32,
    /// Skip (none on a one-page guide) and Next / Done.
    pub skip: Option<Bounds>,
    pub next: Bounds,
    pub next_label: String,
    /// The dots' middles (none on a one-page guide), their side, and which is the page shown.
    pub dots: Vec<Bounds>,
    pub page: u32,
    /// The picture's box on the screen and its scale; its shapes in its own box's units.
    pub picture: Bounds,
    pub picture_scale: f32,
    pub shapes: Vec<GuideShape>,
    /// A card waiting under this one (the guide due with it): drawn under it, smaller and darker
    /// (`behind_fill`, the same corners), peeking out above it.
    pub behind: Option<Bounds>,
    pub behind_fill: u32,
}

/// The guide showing: which, its page, and when the page came (the session's clock).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Showing {
    pub guide: QuickGuide,
    pub page: usize,
    pub since: f64,
}

/// The guides kept as shown, the one showing, and one waiting under it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Guides {
    pub shown: u64,
    pub showing: Option<Showing>,
    pub under: Option<Showing>,
}

impl Guides {
    /// `guide` comes if it hasn't been shown (its bit is set at once, even if it is skipped); over
    /// a card already showing it comes on top, that one waiting under it (a third is lost, its bit
    /// set all the same). True when it came.
    pub fn offer(&mut self, guide: QuickGuide, now: f64) -> bool {
        let bit = guide.bit();
        if bit != 0 && self.shown & bit != 0 {
            return false;
        }
        self.shown |= bit;
        if self.under.is_some() {
            return false;
        }
        self.under = self.showing.take();
        self.showing = Some(Showing { guide, page: 0, since: now });
        true
    }

    /// The card showing goes; the one under it, if any, comes forward.
    pub fn dismiss(&mut self) {
        self.showing = self.under.take();
    }
}

/// easeInOutCubic.
fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x < 0.5 { 4.0 * x * x * x } else { ((2.0 * x - 2.0).powi(3)) / 2.0 + 1.0 }
}

/// A ping-pong of `x` (0..1..0 every 2).
fn pingpong(x: f32) -> f32 {
    let f = x.rem_euclid(2.0);
    if f > 1.0 { 2.0 - f } else { f }
}

fn rect(x: f32, y: f32, width: f32, height: f32, radius: f32, colour: u32, alpha: f32) -> GuideShape {
    GuideShape::Rect { x, y, width, height, radius, colour, alpha }
}

/// The picture of `guide`'s page `page`, `t` seconds into it, in theme `t_`.
fn picture(guide: QuickGuide, page: usize, t: f32, th: &Theme) -> Vec<GuideShape> {
    let mut s = Vec::new();
    let fg = th.foreground;
    match guide {
        QuickGuide::Editor => {
            // a little editor: the canvas, the tool column, the side column, the timeline
            s.push(rect(40.0, 40.0, 320.0, 225.0, 6.0, th.background0, 1.0));
            s.push(rect(85.0, 69.0, 220.0, 162.0, 0.0, 0xFFFFFF, 1.0));
            s.push(rect(40.0, 40.0, 35.0, 225.0, 0.0, th.background2, 1.0));
            s.push(rect(325.0, 40.0, 35.0, 225.0, 0.0, th.background2, 1.0));
            for i in 0..6 {
                let on = page == 0 && i == 1;
                s.push(rect(
                    45.0,
                    48.0 + i as f32 * 35.0,
                    25.0,
                    25.0,
                    4.0,
                    if on { th.accent3 } else { th.background3 },
                    1.0,
                ));
            }
            // the timeline slides away and back on its page (4 s)
            let slide = if page == 1 { pingpong(t / 2.0) * 30.0 } else { 0.0 };
            s.push(rect(40.0, 265.0 - 30.0 + slide, 320.0, 30.0, 0.0, th.background3, 1.0));
            for i in 0..8 {
                s.push(rect(80.0 + i as f32 * 30.0, 270.0 - 30.0 + slide, 24.0, 20.0, 3.0, th.row, 1.0));
            }
            // the actions' menu on its page
            if page == 2 {
                s.push(rect(58.0, 54.0, 200.0, 175.0, 10.0, th.background3, 1.0));
                for i in 0..4 {
                    s.push(rect(70.0, 66.0 + i as f32 * 40.0, 120.0, 14.0, 4.0, th.row, 1.0));
                }
            }
            // the arrow pointing at it, bobbing (1 s back and forth)
            let u = pingpong(t);
            let bob = 8.5 * (0.4 * u + 0.6 * ease(u));
            let (cx, cy, turn) = match page {
                0 => (20.0 - bob, 150.0, -std::f32::consts::FRAC_PI_2),
                1 => (380.0 + bob, 282.5, std::f32::consts::FRAC_PI_2),
                _ => (158.0, 22.5 + bob, 0.0),
            };
            let (c, sn) = (turn.cos(), turn.sin());
            let pts: Vec<f32> = [(-10.0f32, -4.25f32), (0.0, 4.25), (10.0, -4.25)]
                .iter()
                .flat_map(|&(x, y)| [cx + x * c - y * sn, cy + x * sn + y * c])
                .collect();
            s.push(GuideShape::Line {
                points: pts,
                width: 4.0,
                colour: th.accent1,
                alpha: 1.0,
                closed: false,
                dash: 0.0,
            });
        }
        QuickGuide::Effects => {
            let u = (t / 4.0).rem_euclid(1.0);
            let first = u < 0.5;
            let dip = |start: f32| {
                let v = (u - start) / 0.08;
                if (0.0..1.0).contains(&v) { 1.0 - 0.5 * if v < 0.8 { v } else { 1.0 - (v - 0.8) / 0.2 } } else { 1.0 }
            };
            s.push(rect(0.0, 80.0, 400.0, 170.0, 0.0, 0xFFFFFF, 1.0));
            s.push(GuideShape::Ellipse { x: 160.0, y: 125.0, width: 80.0, height: 80.0, colour: 0xFDA319, alpha: 1.0 });
            if first {
                // the effect on: the disc softened by a glow
                for (grow, a) in [(24.0, 0.18), (14.0, 0.25), (6.0, 0.35)] {
                    s.push(GuideShape::Ellipse {
                        x: 160.0 - grow,
                        y: 125.0 - grow,
                        width: 80.0 + 2.0 * grow,
                        height: 80.0 + 2.0 * grow,
                        colour: 0xFDA319,
                        alpha: a,
                    });
                }
            }
            if page == 0 {
                s.push(rect(0.0, 250.0, 400.0, 50.0, 0.0, th.background3, 1.0));
                s.push(rect(120.0, 252.0, 46.0, 46.0, 4.0, th.accent3, if first { 1.0 } else { 0.0 }));
                let a = dip(0.42).min(dip(0.92));
                s.push(GuideShape::Label {
                    x: 131.0,
                    y: 275.0,
                    size: 16.0,
                    text: "FX".into(),
                    colour: fg,
                    alpha: 0.9 * a,
                });
            } else {
                s.push(rect(0.0, 80.0, 50.0, 170.0, 0.0, th.background3, 1.0));
                s.push(rect(2.0, 92.0, 46.0, 46.0, 4.0, th.accent3, if first { 1.0 } else { 0.0 }));
                s.push(rect(2.0, 142.0, 46.0, 46.0, 4.0, th.accent3, if first { 0.0 } else { 1.0 }));
                // the transform tool (an arrow) and the brush (a nib)
                s.push(GuideShape::Line {
                    points: vec![17.0, 102.0, 17.0, 126.0, 23.0, 120.0, 33.0, 120.0],
                    width: 3.0,
                    colour: fg,
                    alpha: 0.9 * dip(0.92),
                    closed: true,
                    dash: 0.0,
                });
                s.push(GuideShape::Line {
                    points: vec![32.0, 154.0, 18.0, 174.0],
                    width: 6.0,
                    colour: fg,
                    alpha: 0.9 * dip(0.42),
                    closed: false,
                    dash: 0.0,
                });
            }
        }
        QuickGuide::PixelLayer => {
            s.push(rect(0.0, 80.0, 400.0, 220.0, 0.0, th.background2, 1.0));
            s.push(rect(100.0, 120.0, 200.0, 140.0, 0.0, 0xFFFFFF, 1.0));
            let moving = |from: f32, to: f32| ease((t - from) / (to - from));
            let shift = match page {
                0 => moving(0.5, 1.5),
                1 => moving(1.6, 2.6),
                _ => 0.0,
            };
            let (dx, dy) = (-80.0 * shift, -30.0 * shift);
            // our own scribble on the layer
            let scribble: Vec<f32> = (0..=24)
                .flat_map(|i| {
                    let a = i as f32 / 24.0;
                    [130.0 + 140.0 * a + dx, 190.0 + 28.0 * (a * 9.0).sin() + dy]
                })
                .collect();
            s.push(GuideShape::Line {
                points: scribble,
                width: 7.0,
                colour: 0x3B6FD8,
                alpha: 1.0,
                closed: false,
                dash: 0.0,
            });
            if page == 0 {
                let border = ease((t - 0.5) / 0.3);
                s.push(GuideShape::Line {
                    points: vec![
                        100.0 + dx,
                        140.0 + dy,
                        300.0 + dx,
                        140.0 + dy,
                        300.0 + dx,
                        240.0 + dy,
                        100.0 + dx,
                        240.0 + dy,
                    ],
                    width: border.max(0.01),
                    colour: 0x505050,
                    alpha: if border > 0.0 { 1.0 } else { 0.0 },
                    closed: true,
                    dash: 0.0,
                });
            } else {
                s.push(rect(0.0, 80.0, 50.0, 220.0, 0.0, th.background3, 1.0));
                let selecting = page == 1 && t < 1.2;
                s.push(rect(
                    2.0,
                    117.0,
                    46.0,
                    46.0,
                    4.0,
                    th.accent3,
                    if page == 1 && !selecting || page == 2 && t >= 0.5 { 1.0 } else { 0.0 },
                ));
                s.push(rect(2.0, 167.0, 46.0, 46.0, 4.0, th.accent3, if selecting { 1.0 } else { 0.0 }));
                let shown = page == 1 || t >= 1.5;
                if shown {
                    let ring: Vec<f32> = (0..48)
                        .flat_map(|i| {
                            let a = i as f32 / 48.0 * std::f32::consts::TAU;
                            [200.0 + 94.0 * a.cos() + dx, 190.0 + 50.0 * a.sin() + dy]
                        })
                        .collect();
                    s.push(GuideShape::Line {
                        points: ring,
                        width: 1.0,
                        colour: 0x787878,
                        alpha: 1.0,
                        closed: true,
                        dash: 6.0,
                    });
                }
            }
        }
        QuickGuide::Parallax => {
            let sky = 0xFABA96;
            s.push(rect(0.0, 80.0, 560.0, 220.0, 0.0, sky, 1.0));
            let cycle = (t / 5.0).floor() as i64 % 5;
            let f = (t / 5.0).rem_euclid(1.0);
            let pan = |p: f32| 8.0 + (560.0 - 8.0 - 220.0 - 8.0) * (0.8 * pingpong(p) + 0.2 * ease(pingpong(p)));
            let camera_x = match cycle {
                1 => pan(f + 0.5),
                2 => pan(f + 1.5),
                _ => 170.0,
            };
            let rows = if cycle == 0 { ((f * 8.0).floor() as usize + 1).min(8) } else { 8 };
            // eight rows of our own hills, far to near; far rows follow the camera
            for k in 0..rows {
                let i = 7 - k;
                let depth = i as f32 / 8.0;
                let shade = chrome::over(0x2A1810, 1.0 - (0.98 * depth + 0.1 * (1.0 - depth)), sky);
                let shift = (camera_x - 170.0) * depth;
                let base = 300.0 - 12.0 * i as f32;
                let mut pts = vec![0.0, 300.0];
                for j in 0..=14 {
                    let x = j as f32 * 40.0 - 20.0 + shift + (i as f32 * 13.0) % 40.0;
                    let peak = 18.0 + ((j * 7 + i * 5) % 5) as f32 * 6.0;
                    pts.extend([x, base - if j % 2 == 0 { peak } else { 4.0 }]);
                }
                pts.extend([560.0, 300.0]);
                s.push(GuideShape::Skyline { points: pts, colour: shade, alpha: 1.0 });
            }
            s.push(GuideShape::Line {
                points: vec![camera_x, 100.0, camera_x + 220.0, 100.0, camera_x + 220.0, 280.0, camera_x, 280.0],
                width: 1.0,
                colour: 0x000000,
                alpha: 1.0,
                closed: true,
                dash: 0.0,
            });
            if cycle == 0 {
                let depth = ((1.0 - f) * 8.0).floor() / 8.0 * 100.0;
                s.push(GuideShape::Label {
                    x: 0.0,
                    y: 326.0,
                    size: 17.5,
                    text: format!("Depth: {depth:.0}%"),
                    colour: fg,
                    alpha: 0.7,
                });
            }
        }
        QuickGuide::IkLoop => {
            let u = pingpong(t / 1.6);
            let a = -0.6 + 0.9 * ease(u);
            let (x0, y0) = (120.0, 220.0);
            let (x1, y1) = (x0 + 110.0 * a.cos(), y0 - 110.0 * a.sin().abs() - 20.0);
            let (x2, y2) = (x1 + 90.0, y1 + 40.0 * a);
            s.push(rect(0.0, 80.0, 392.0, 220.0, 8.0, th.background2, 1.0));
            s.push(GuideShape::Line {
                points: vec![x0, y0, x1, y1, x2, y2],
                width: 6.0,
                colour: th.accent1,
                alpha: 1.0,
                closed: false,
                dash: 0.0,
            });
            s.push(GuideShape::Ellipse {
                x: x2 - 9.0,
                y: y2 - 9.0,
                width: 18.0,
                height: 18.0,
                colour: 0xE3BA29,
                alpha: 1.0,
            });
            for (i, (label, indent)) in [("Arm", 0.0), ("Hand", 20.0), ("Target", 40.0)].iter().enumerate() {
                let y = 100.0 + i as f32 * 48.0;
                s.push(rect(
                    400.0 + indent,
                    y,
                    160.0 - indent,
                    40.0,
                    8.0,
                    if i == 2 { th.accent2 } else { th.row },
                    1.0,
                ));
                s.push(GuideShape::Label {
                    x: 412.0 + indent,
                    y: y + 20.0,
                    size: 15.0,
                    text: (*label).into(),
                    colour: fg,
                    alpha: 0.9,
                });
            }
        }
    }
    s
}

/// The card for `showing` on a screen `width` × `height`, `t` seconds into its page, in the light
/// theme or not, over another card waiting under it (`stacked`) or not: as measured, in the
/// screen's middle, where it fits with [`CARD_MARGIN`] round it; else scaled down whole (its
/// picture, words, buttons and dots with it) to fit within that, Skip and Next keeping their
/// measured height to tap (about their scaled middle).
pub(crate) fn guide_view(
    showing: Showing,
    width: f32,
    height: f32,
    t: f32,
    light: bool,
    stacked: bool,
) -> QuickGuideView {
    let th = chrome::theme_of(light);
    let pages = showing.guide.pages();
    let n = pages.len();
    let page = showing.page.min(n.saturating_sub(1));
    let (caption, title, text) = pages.get(page).copied().unwrap_or(("", "", ""));
    let card_height = if stacked { STACKED_CARD_HEIGHT } else { CARD_HEIGHT };
    let k = scale_for(width, height, card_height);
    let (w, h) = (CARD_WIDTH * k, card_height * k);
    let card = Bounds { x: (width - w) / 2.0, y: (height - h) / 2.0, width: w, height: h };
    // a box laid out on the card as measured (its units), scaled with it
    let at = |x: f32, y: f32, bw: f32, bh: f32| Bounds {
        x: card.x + x * k,
        y: card.y + y * k,
        width: bw * k,
        height: bh * k,
    };
    let row = card_height - BUTTON_BOTTOM - BUTTON_HEIGHT;
    let one = n < 2;
    let dots_w = n as f32 * DOT_PITCH;
    let dots = if one {
        Vec::new()
    } else {
        (0..n)
            .map(|i| {
                let cx = CARD_WIDTH / 2.0 - dots_w / 2.0 + (i as f32 + 0.5) * DOT_PITCH;
                at(cx - DOT / 2.0, row + BUTTON_HEIGHT / 2.0 - DOT / 2.0, DOT, DOT)
            })
            .collect()
    };
    let (pw, ph) = showing.guide.picture_size();
    let shrink = if pw > PICTURE_SHARE * CARD_WIDTH { PICTURE_SHARE * CARD_WIDTH / pw } else { 1.0 };
    let picture_box = at((CARD_WIDTH - pw * shrink) / 2.0, (card_height - ph * shrink) / 2.0, pw * shrink, ph * shrink);
    // a button's box to tap: never shorter than measured
    let tap = |b: Bounds| {
        let height = b.height.max(BUTTON_HEIGHT);
        Bounds { y: b.y + (b.height - height) / 2.0, height, ..b }
    };
    let fill = th.background1;
    QuickGuideView {
        guide: showing.guide,
        card,
        radius: CARD_RADIUS * k,
        fill,
        dim: DIM,
        caption: caption.into(),
        title: title.into(),
        text: text.into(),
        caption_box: at(INSET, CAPTION_TOP, 500.0, CAPTION_HEIGHT),
        title_box: at(INSET, TITLE_TOP, 500.0, TITLE_HEIGHT),
        text_box: at(INSET, TEXT_TOP, CARD_WIDTH - 2.0 * INSET, TEXT_HEIGHT),
        caption_size: CAPTION_SIZE * k,
        title_size: TITLE_SIZE * k,
        text_size: TEXT_SIZE * k,
        button_size: BUTTON_SIZE * k,
        foreground: th.foreground,
        text_colour: chrome::over(th.foreground, 0.7, fill),
        button_colour: chrome::over(th.foreground, 0.9, fill),
        skip: (!one).then(|| tap(at(INSET, row, BUTTON_WIDTH, BUTTON_HEIGHT))),
        next: tap(at(CARD_WIDTH - INSET - BUTTON_WIDTH, row, BUTTON_WIDTH, BUTTON_HEIGHT)),
        next_label: if page + 1 >= n { "Done".into() } else { "Next".into() },
        dots,
        page: page as u32,
        picture: picture_box,
        picture_scale: shrink * k,
        shapes: picture(showing.guide, page, t.max(0.0), th),
        behind: stacked.then(|| {
            let (bw, bh) = (CARD_WIDTH * BEHIND_SCALE * k, CARD_HEIGHT * BEHIND_SCALE * k);
            Bounds { x: (width - bw) / 2.0, y: card.y - BEHIND_RISE * k, width: bw, height: bh }
        }),
        behind_fill: chrome::over(0x000000, BEHIND_DARKEN, fill),
    }
}

impl State {
    /// `guide` comes if it hasn't been shown yet (kept with the settings).
    pub(crate) fn offer_guide(&mut self, guide: QuickGuide, now: f64) {
        let before = self.guides.shown;
        self.guides.offer(guide, now);
        if self.guides.shown != before {
            crate::settings_api::keep_settings(self);
        }
    }
}

#[uniffi::export]
impl Session {
    /// The editor came on the screen: its guide comes the first time.
    pub fn editor_shown(&self) {
        let now = self.shared.now();
        self.with(|st| st.offer_guide(QuickGuide::Editor, now));
    }

    /// Shows `guide` now, whether or not it was shown before (the bone card's warning shows the IK
    /// loop's).
    pub fn show_quick_guide(&self, guide: QuickGuide) {
        let now = self.shared.now();
        self.with(|st| {
            if st.guides.showing.is_none() {
                st.guides.showing = Some(Showing { guide, page: 0, since: now });
            }
        });
    }

    /// The guide showing, laid on a screen `width` × `height`.
    pub fn quick_guide(&self, width: f32, height: f32) -> Option<QuickGuideView> {
        let now = self.shared.now();
        self.with(|st| {
            let showing = st.guides.showing?;
            let light = st.prefs.index(crate::settings::Pref::Theme) == 1;
            let stacked = st.guides.under.is_some();
            Some(guide_view(showing, width, height, (now - showing.since) as f32, light, stacked))
        })
    }

    /// Next: the next page (its picture from its start), or Done on the last: the card goes (the
    /// one under it, if any, comes forward).
    pub fn quick_guide_next(&self) {
        let now = self.shared.now();
        self.with(|st| {
            if let Some(s) = st.guides.showing.as_mut() {
                if s.page + 1 < s.guide.pages().len() {
                    s.page += 1;
                    s.since = now;
                } else {
                    st.guides.dismiss();
                }
            }
        });
    }

    /// Skip: the card goes (the one under it, if any, comes forward).
    pub fn quick_guide_skip(&self) {
        self.with(|st| st.guides.dismiss());
    }

    /// A tap beside the card (on the dimmed editor): on its last page the card goes as Done does;
    /// on an earlier page nothing happens (the editor under it takes no tap either way).
    pub fn quick_guide_outside(&self) {
        self.with(|st| {
            if st.guides.showing.is_some_and(|s| s.page + 1 >= s.guide.pages().len()) {
                st.guides.dismiss();
            }
        });
    }

    /// A dot tapped: its page.
    pub fn quick_guide_page(&self, page: u32) {
        let now = self.shared.now();
        self.with(|st| {
            if let Some(s) = st.guides.showing.as_mut()
                && (page as usize) < s.guide.pages().len()
                && s.page != page as usize
            {
                s.page = page as usize;
                s.since = now;
            }
        });
    }
}

#[cfg(test)]
mod tests;
