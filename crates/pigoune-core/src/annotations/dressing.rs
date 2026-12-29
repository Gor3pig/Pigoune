use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Color, Crop};

pub const LARGEST_MARGIN: u32 = 20;
pub const LARGEST_CORNERS: u32 = 60;
pub const STRONGEST_SHADOW: u32 = 100;

const MARGIN_UNITS: f64 = 100.0;
const CORNER_UNITS: f64 = 1000.0;
const SHADOW_DROP_SHARE: f64 = 0.018;
const SHADOW_BLUR_SHARE: f64 = 0.055;
const SHADOW_OPACITY_PER_UNIT: f64 = 0.007;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Background {
    Gradient { start: Color, end: Color },
    Color { color: Color },
    Transparent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dressing {
    pub background: Background,
    pub margin: u32,
    pub corners: u32,
    pub shadow: u32,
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DressedFrame {
    pub width: u32,
    pub height: u32,
    pub margin: u32,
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
    pub fn margin_around(&self, width: f64, height: f64) -> f64 {
        reference_side(width, height) * f64::from(self.margin.min(LARGEST_MARGIN)) / MARGIN_UNITS
    }

    #[must_use]
    pub fn margin_shares(&self, width: f64, height: f64) -> (f64, f64) {
        let margin = self.margin_around(width, height);
        let share = |side: f64| margin / (side + margin * 2.0).max(1.0);
        (share(width), share(height))
    }

    #[must_use]
    pub fn frame(&self, width: u32, height: u32) -> DressedFrame {
        let (exact_width, exact_height) = (f64::from(width), f64::from(height));
        let reference = reference_side(exact_width, exact_height);
        let margin = whole(self.margin_around(exact_width, exact_height));
        let around = margin.saturating_mul(2);
        let radius = reference * f64::from(self.corners.min(LARGEST_CORNERS)) / CORNER_UNITS;
        let strength = self.shadow.min(STRONGEST_SHADOW);
        DressedFrame {
            width: width.saturating_add(around),
            height: height.saturating_add(around),
            margin,
            radius: radius.min(exact_width.min(exact_height) / 2.0),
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
