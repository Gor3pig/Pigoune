use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::arrangement::pixels;
use super::{CaptureFrame, Color, Companion, Crop, Rect};

pub const LARGEST_MARGIN: u32 = 20;
pub const LARGEST_CORNERS: u32 = 60;
pub const STRONGEST_SHADOW: u32 = 100;

const MARGIN_UNITS: f64 = 100.0;
const CORNER_UNITS: f64 = 1000.0;
const UNITS: f64 = 100.0;
const SHADOW_DROP_SHARE: f64 = 0.018;
const SHADOW_BLUR_SHARE: f64 = 0.055;
const SHADOW_OPACITY_PER_UNIT: f64 = 0.007;
const GAP_SHARE: f64 = 0.06;
const FAN_ACROSS: f64 = 0.30;
const FAN_DOWN: f64 = 0.14;
const FAN_TILT: f64 = -5.0;
const FAN_SECOND_TILT: f64 = 6.0;
const PRECISE_SIDE: f64 = 1024.0;
const LONGEST_CANVAS_SIDE: f64 = 30_000.0;
const MOST_CANVAS_PIXELS: f64 = 128_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Background {
    Gradient { start: Color, end: Color },
    Color { color: Color },
    Transparent,
    Picture { file: Companion, tint: Color },
    Blur,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CanvasFormat {
    #[default]
    Auto,
    Square,
    Wide,
    Banner,
}

impl CanvasFormat {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Square, Self::Wide, Self::Banner];

    fn proportions(self) -> Option<f64> {
        match self {
            Self::Auto => None,
            Self::Square => Some(1.0),
            Self::Wide => Some(16.0 / 9.0),
            Self::Banner => Some(2.5),
        }
    }

    fn canvas_around(self, width: f64, height: f64) -> (f64, f64) {
        let Some(wanted) = self.proportions() else {
            return (width, height);
        };
        let widest = (MOST_CANVAS_PIXELS / height.max(1.0)).min(LONGEST_CANVAS_SIDE);
        let tallest = (MOST_CANVAS_PIXELS / width.max(1.0)).min(LONGEST_CANVAS_SIDE);
        if width < height * wanted {
            ((height * wanted).min(widest).max(width), height)
        } else {
            (width, (width / wanted).min(tallest).max(height))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureLayout {
    #[default]
    One,
    Side,
    Fan,
}

impl CaptureLayout {
    pub const ALL: [Self; 3] = [Self::One, Self::Side, Self::Fan];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dressing {
    pub background: Background,
    pub margin: u32,
    pub corners: u32,
    pub shadow: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub frame: CaptureFrame,
    #[serde(default, skip_serializing_if = "is_default")]
    pub format: CanvasFormat,
    #[serde(default, skip_serializing_if = "is_default")]
    pub layout: CaptureLayout,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<Companion>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub drop: f64,
    pub blur: f64,
    pub opacity: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edges {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SecondCapture {
    pub left: u32,
    pub top: u32,
    pub tilt: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DressedFrame {
    pub width: u32,
    pub height: u32,
    pub left: u32,
    pub top: u32,
    pub around: Edges,
    pub unit: f64,
    pub top_radius: f64,
    pub radius: f64,
    pub shadow: Option<Shadow>,
    pub tilt: f64,
    pub second: Option<SecondCapture>,
}

impl Dressing {
    #[must_use]
    pub fn new(background: Background, margin: u32, corners: u32, shadow: u32) -> Self {
        Self {
            background,
            margin,
            corners,
            shadow,
            frame: CaptureFrame::None,
            format: CanvasFormat::Auto,
            layout: CaptureLayout::One,
            second: None,
            hidden: false,
            extra: Map::new(),
        }
        .within_limits()
    }

    #[must_use]
    pub fn within_limits(mut self) -> Self {
        self.margin = self.margin.min(LARGEST_MARGIN);
        self.corners = self.corners.min(LARGEST_CORNERS);
        self.shadow = self.shadow.min(STRONGEST_SHADOW);
        self
    }

    #[must_use]
    pub fn with_background(mut self, background: Background) -> Self {
        self.background = background;
        self
    }

    #[must_use]
    pub fn with_hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }

    #[must_use]
    pub fn with_format(mut self, format: CanvasFormat) -> Self {
        self.format = format;
        self
    }

    #[must_use]
    pub fn with_frame(mut self, frame: CaptureFrame) -> Self {
        self.frame = frame;
        self
    }

    #[must_use]
    pub fn background_companion(&self) -> Option<Companion> {
        match self.background {
            Background::Picture { file, .. } => Some(file),
            _ => None,
        }
    }

    fn margin_around(&self, width: f64, height: f64) -> f64 {
        reference_side(width, height) * f64::from(self.margin.min(LARGEST_MARGIN)) / MARGIN_UNITS
    }

    #[must_use]
    pub fn with_layout(mut self, layout: CaptureLayout) -> Self {
        self.layout = layout;
        self
    }

    #[must_use]
    pub fn with_second(mut self, second: Option<Companion>) -> Self {
        self.second = second;
        self
    }

    #[must_use]
    pub fn companions(&self) -> Vec<Companion> {
        self.background_companion()
            .into_iter()
            .chain(self.second)
            .collect()
    }

    #[must_use]
    pub fn shown_layout(&self, width: u32, height: u32) -> CaptureLayout {
        if self.second.is_some() && two_captures_fit(width, height) {
            self.layout
        } else {
            CaptureLayout::One
        }
    }

    #[must_use]
    pub fn edge_shares(&self, width: f64, height: f64) -> Edges {
        let enlarged = (PRECISE_SIDE / width.max(height).max(1.0)).ceil();
        let layout = self.shown_layout(whole(width), whole(height));
        let (width, height) = (width * enlarged, height * enlarged);
        let frame = self.arranged(layout, whole(width), whole(height));
        let canvas = (
            f64::from(frame.width.max(1)),
            f64::from(frame.height.max(1)),
        );
        let left = f64::from(frame.left) / canvas.0;
        let top = f64::from(frame.top) / canvas.1;
        Edges {
            left,
            top,
            right: (1.0 - left - width / canvas.0).max(0.0),
            bottom: (1.0 - top - height / canvas.1).max(0.0),
        }
    }

    #[must_use]
    pub fn frame(&self, width: u32, height: u32) -> DressedFrame {
        self.arranged(self.shown_layout(width, height), width, height)
    }

    fn radii(&self, card: (u32, u32), reference: f64, bar: u32) -> (f64, f64) {
        let most = f64::from(card.0.min(card.1)) / 2.0;
        if !self.frame.follows_the_corners() {
            let own = (reference * self.frame.own_corners() / UNITS).min(most);
            return (own, own);
        }
        let wanted = reference * f64::from(self.corners.min(LARGEST_CORNERS)) / CORNER_UNITS;
        let radius = wanted.min(most);
        if self.frame.has_a_title_bar() && bar > 0 {
            (0.0, radius.min(f64::from(bar)))
        } else if self.frame == CaptureFrame::VideoPlayer {
            (radius, 0.0)
        } else {
            (radius, radius)
        }
    }

    fn arranged(&self, layout: CaptureLayout, width: u32, height: u32) -> DressedFrame {
        let (exact_width, exact_height) = (f64::from(width), f64::from(height));
        let reference = reference_side(exact_width, exact_height);
        let around = whole(self.margin_around(exact_width, exact_height)).saturating_mul(2);
        let around_capture = Around::of(self.frame, width, height);
        let card = around_capture.card(width, height);
        let cards = Cards::placed(layout, card, reference);
        let least = (
            cards.size.0.saturating_add(around),
            cards.size.1.saturating_add(around),
        );
        let (canvas_width, canvas_height) = self
            .format
            .canvas_around(f64::from(least.0), f64::from(least.1));
        let canvas = (
            whole(canvas_width).max(least.0),
            whole(canvas_height).max(least.1),
        );
        let (left, top) = (
            (canvas.0 - cards.size.0) / 2 + around_capture.left,
            (canvas.1 - cards.size.1) / 2 + around_capture.top,
        );
        let (top_radius, radius) = self.radii(card, reference, around_capture.top);
        let strength = self.shadow.min(STRONGEST_SHADOW);
        DressedFrame {
            width: canvas.0,
            height: canvas.1,
            left: left + cards.first.0,
            top: top + cards.first.1,
            around: around_capture.edges(),
            unit: reference / UNITS,
            top_radius,
            radius,
            shadow: (strength > 0).then(|| Shadow {
                drop: reference * SHADOW_DROP_SHARE,
                blur: reference * SHADOW_BLUR_SHARE,
                opacity: f64::from(strength) * SHADOW_OPACITY_PER_UNIT,
            }),
            tilt: cards.tilt,
            second: cards.second.map(|second| SecondCapture {
                left: left + second.left,
                top: top + second.top,
                tilt: second.tilt,
            }),
        }
    }
}

struct Around {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

impl Around {
    fn of(frame: CaptureFrame, width: u32, height: u32) -> Self {
        let unit = reference_side(f64::from(width), f64::from(height)) / UNITS;
        let shares = frame.thickness(height > width);
        let side = |share: f64| {
            if frame.has_a_title_bar() {
                whole(share * unit)
            } else {
                whole_above(share * unit)
            }
        };
        Self {
            left: side(shares.left),
            top: side(shares.top),
            right: side(shares.right),
            bottom: side(shares.bottom),
        }
    }

    fn card(&self, width: u32, height: u32) -> (u32, u32) {
        (
            width.saturating_add(self.left).saturating_add(self.right),
            height.saturating_add(self.top).saturating_add(self.bottom),
        )
    }

    fn edges(&self) -> Edges {
        Edges {
            left: f64::from(self.left),
            top: f64::from(self.top),
            right: f64::from(self.right),
            bottom: f64::from(self.bottom),
        }
    }
}

struct Cards {
    size: (u32, u32),
    first: (u32, u32),
    tilt: f64,
    second: Option<SecondCapture>,
}

impl Cards {
    fn placed(layout: CaptureLayout, (width, height): (u32, u32), reference: f64) -> Self {
        match layout {
            CaptureLayout::One => Self {
                size: (width, height),
                first: (0, 0),
                tilt: 0.0,
                second: None,
            },
            CaptureLayout::Side => {
                let beside = width.saturating_add(whole(reference * GAP_SHARE));
                Self {
                    size: (beside.saturating_add(width), height),
                    first: (0, 0),
                    tilt: 0.0,
                    second: Some(SecondCapture {
                        left: beside,
                        top: 0,
                        tilt: 0.0,
                    }),
                }
            }
            CaptureLayout::Fan => Self::fanned_out(f64::from(width), f64::from(height), reference),
        }
    }

    fn fanned_out(width: f64, height: f64, reference: f64) -> Self {
        let step = width.min(reference);
        let (across, down) = (step * FAN_ACROSS, step * FAN_DOWN);
        let first = overhang(width, height, FAN_TILT);
        let second = overhang(width, height, FAN_SECOND_TILT);
        let left = first.0.max(second.0 - across);
        let top = second.1.max(first.1 - down);
        let right = (left + first.0).max(left + across + second.0);
        let bottom = (top + down + first.1).max(top + second.1);
        Self {
            size: (whole_above(right + width), whole_above(bottom + height)),
            first: (whole(left), whole(top + down)),
            tilt: FAN_TILT,
            second: Some(SecondCapture {
                left: whole(left + across),
                top: whole(top),
                tilt: FAN_SECOND_TILT,
            }),
        }
    }
}

fn overhang(width: f64, height: f64, degrees: f64) -> (f64, f64) {
    let (sine, cosine) = degrees.to_radians().abs().sin_cos();
    (
        (width * cosine + height * sine - width) / 2.0,
        (width * sine + height * cosine - height) / 2.0,
    )
}

#[must_use]
pub fn two_captures_fit(width: u32, height: u32) -> bool {
    let (exact_width, exact_height) = (f64::from(width), f64::from(height));
    let reference = reference_side(exact_width, exact_height);
    let around = reference * f64::from(LARGEST_MARGIN) / MARGIN_UNITS * 2.0;
    let thickest = CaptureFrame::thickest(height > width);
    let unit = reference / UNITS;
    let card = (
        whole_above(exact_width + unit * (thickest.left + thickest.right)),
        whole_above(exact_height + unit * (thickest.top + thickest.bottom)),
    );
    [CaptureLayout::Side, CaptureLayout::Fan]
        .into_iter()
        .all(|layout| {
            let cards = Cards::placed(layout, card, reference);
            let (wide, high) = (
                f64::from(cards.size.0) + around,
                f64::from(cards.size.1) + around,
            );
            wide.max(high) <= LONGEST_CANVAS_SIDE && wide * high <= MOST_CANVAS_PIXELS
        })
}

pub(super) fn final_canvas(area: Crop, dressing: Option<&Dressing>) -> Rect {
    let (left, top) = (pixels(area.x), pixels(area.y));
    let Some(dressing) = dressing else {
        return Rect {
            x: left,
            y: top,
            width: pixels(area.width),
            height: pixels(area.height),
        };
    };
    let frame = dressing.frame(area.width, area.height);
    Rect {
        x: left - pixels(frame.left),
        y: top - pixels(frame.top),
        width: pixels(frame.width),
        height: pixels(frame.height),
    }
}

#[must_use]
pub fn final_size(
    natural: (u32, u32),
    crop: Option<Crop>,
    dressing: Option<&Dressing>,
) -> (u32, u32) {
    let (width, height) = crop.map_or(natural, |crop| (crop.width, crop.height));
    dressing.map_or((width, height), |dressing| {
        let frame = dressing.frame(width, height);
        (frame.width, frame.height)
    })
}

fn is_default<Setting: Default + PartialEq>(setting: &Setting) -> bool {
    *setting == Setting::default()
}

fn reference_side(width: f64, height: f64) -> f64 {
    width.max(height).min(width.min(height) * 2.0)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a margin is a small share of a side that fits in u32"
)]
fn whole(length: f64) -> u32 {
    length.round().max(0.0) as u32
}

fn whole_above(length: f64) -> u32 {
    whole(length.ceil())
}
