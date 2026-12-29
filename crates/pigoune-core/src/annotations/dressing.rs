use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Color, Companion, Crop};

pub const LARGEST_MARGIN: u32 = 20;
pub const LARGEST_CORNERS: u32 = 60;
pub const STRONGEST_SHADOW: u32 = 100;

const MARGIN_UNITS: f64 = 100.0;
const CORNER_UNITS: f64 = 1000.0;
const BAR_SHARE: f64 = 0.05;
const SHADOW_DROP_SHARE: f64 = 0.018;
const SHADOW_BLUR_SHARE: f64 = 0.055;
const SHADOW_OPACITY_PER_UNIT: f64 = 0.007;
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
pub enum CaptureFrame {
    #[default]
    None,
    Window,
    Browser,
}

impl CaptureFrame {
    pub const ALL: [Self; 3] = [Self::None, Self::Window, Self::Browser];

    fn bar(self, reference: f64) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Window | Self::Browser => reference * BAR_SHARE,
        }
    }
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
pub struct DressedFrame {
    pub width: u32,
    pub height: u32,
    pub left: u32,
    pub top: u32,
    pub bar: u32,
    pub radius: f64,
    pub shadow: Option<Shadow>,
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
    pub fn edge_shares(&self, width: f64, height: f64) -> Edges {
        let margin = self.margin_around(width, height);
        let bar = self.frame.bar(reference_side(width, height));
        let card = height + bar;
        let (canvas_width, canvas_height) = self
            .format
            .canvas_around(width + margin * 2.0, card + margin * 2.0);
        let across = (canvas_width - width) / 2.0 / canvas_width.max(1.0);
        let down = (canvas_height - card) / 2.0 / canvas_height.max(1.0);
        Edges {
            left: across,
            top: down + bar / canvas_height.max(1.0),
            right: across,
            bottom: down,
        }
    }

    #[must_use]
    pub fn frame(&self, width: u32, height: u32) -> DressedFrame {
        let (exact_width, exact_height) = (f64::from(width), f64::from(height));
        let reference = reference_side(exact_width, exact_height);
        let around = whole(self.margin_around(exact_width, exact_height)).saturating_mul(2);
        let bar = whole(self.frame.bar(reference));
        let card = height.saturating_add(bar);
        let least = (width.saturating_add(around), card.saturating_add(around));
        let (canvas_width, canvas_height) = self
            .format
            .canvas_around(f64::from(least.0), f64::from(least.1));
        let canvas = (
            whole(canvas_width).max(least.0),
            whole(canvas_height).max(least.1),
        );
        let wanted = reference * f64::from(self.corners.min(LARGEST_CORNERS)) / CORNER_UNITS;
        let radius = wanted.min(exact_width.min(f64::from(card)) / 2.0);
        let strength = self.shadow.min(STRONGEST_SHADOW);
        DressedFrame {
            width: canvas.0,
            height: canvas.1,
            left: (canvas.0 - width) / 2,
            top: (canvas.1 - card) / 2 + bar,
            bar,
            radius: if bar == 0 {
                radius
            } else {
                radius.min(f64::from(bar))
            },
            shadow: (strength > 0).then(|| Shadow {
                drop: reference * SHADOW_DROP_SHARE,
                blur: reference * SHADOW_BLUR_SHARE,
                opacity: f64::from(strength) * SHADOW_OPACITY_PER_UNIT,
            }),
        }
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
