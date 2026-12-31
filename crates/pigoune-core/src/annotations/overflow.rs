use serde_json::Value;

use super::arrangement::{Pose, carried, pixels};
use super::bubble::{bubble_parts, bubble_words_box};
use super::geometry::{
    arrow_curve_control, arrow_head, curve_polyline, head_size_factor, ink_drift, normalized,
    points_bounds, rotate_point, rotation_of, shape_pivot, text_visual_bounds,
};
use super::tools::Outline;
use super::{AnnotationDocument, Crop, Geometry, Point, Rect, Shape};

const PLACED_IN: &str = "placed_in";
const SQUARE_CORNER: f32 = 0.75;
const RING_SHARE: f32 = 0.08;
const THINNEST_RING: f32 = 0.75;
const ELLIPSE_CORNERS: u16 = 48;

pub struct Overflow<'a> {
    pub document: &'a AnnotationDocument,
    pub picture: Option<(u32, u32)>,
    pub measure: &'a dyn Fn(&Shape) -> (f32, f32),
}

impl Overflow<'_> {
    #[must_use]
    pub fn allows(&self, index: usize) -> bool {
        let Some(shape) = self.document.objects.get(index).and_then(|o| o.shape()) else {
            return false;
        };
        self.document.shown_dressing().is_some()
            && shape.definition().is_some()
            && !self.is_cut_by_the_crop(shape)
    }

    #[must_use]
    pub fn is_cut_by_the_crop(&self, shape: &Shape) -> bool {
        let Some(crop) = self.document.crop else {
            return false;
        };
        let flat;
        let shape = match self.document.pose_of_the_first(self.picture) {
            Some(pose) => {
                flat = carried(shape, pose, Pose::FLAT, self.measure);
                &flat
            }
            None => shape,
        };
        let Some(ink) = ink_bounds(shape, self.measure) else {
            return false;
        };
        let now = Sides::of(crop);
        let then = shape
            .place()
            .map_or_else(|| Sides::of_a_picture(self.picture, now), Sides::of);
        (ink.x < now.left && now.left > then.left)
            || (ink.y < now.top && now.top > then.top)
            || (ink.x + ink.width > now.right && now.right < then.right)
            || (ink.y + ink.height > now.bottom && now.bottom < then.bottom)
    }
}

#[derive(Debug, Clone, Copy)]
struct Sides {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Sides {
    fn of(crop: Crop) -> Self {
        Self {
            left: pixels(crop.x),
            top: pixels(crop.y),
            right: pixels(crop.x.saturating_add(crop.width)),
            bottom: pixels(crop.y.saturating_add(crop.height)),
        }
    }

    fn of_a_picture(size: Option<(u32, u32)>, crop: Self) -> Self {
        let (right, bottom) = size.map_or((f32::INFINITY, f32::INFINITY), |(width, height)| {
            (pixels(width), pixels(height))
        });
        Self {
            left: 0.0,
            top: 0.0,
            right: right.max(crop.right),
            bottom: bottom.max(crop.bottom),
        }
    }
}

fn around_both(first: Crop, second: Crop) -> Crop {
    let end = |start: u32, length: u32| start.saturating_add(length);
    let (x, y) = (first.x.min(second.x), first.y.min(second.y));
    let right = end(first.x, first.width).max(end(second.x, second.width));
    let bottom = end(first.y, first.height).max(end(second.y, second.height));
    Crop {
        x,
        y,
        width: right - x,
        height: bottom - y,
    }
}

fn ink_bounds(shape: &Shape, measure: &dyn Fn(&Shape) -> (f32, f32)) -> Option<Rect> {
    let outline = shape.definition().map(|definition| definition.outline);
    let has_words = matches!(outline, Some(Outline::TextBox | Outline::Bubble));
    let extent = has_words.then(|| measure(shape));
    let line = shape.number("width") * SQUARE_CORNER + tremor(shape);
    let (mut points, reach) = match (&shape.geometry, outline) {
        (Geometry::Box(bounds), Some(Outline::Ellipse)) => (ellipse(normalized(*bounds)), line),
        (Geometry::Box(bounds), Some(Outline::Rectangle)) => (corners(normalized(*bounds)), line),
        (Geometry::Box(_), Some(Outline::Bubble)) => {
            let words = extent.and_then(|extent| bubble_words_box(shape, extent));
            let parts = bubble_parts(shape).unwrap_or_default();
            let points = parts.into_iter().flatten();
            (
                points.chain(words.into_iter().flat_map(corners)).collect(),
                line,
            )
        }
        (Geometry::Box(bounds), _) => (corners(normalized(*bounds)), 0.0),
        (Geometry::TwoPoints { from, to }, _) => (segment(shape, *from, *to), line),
        (Geometry::Polyline(points), _) => (points.clone(), line),
        (Geometry::Anchor(at), Some(Outline::Disc)) => (vec![*at], reach_of_a_badge(shape)),
        (Geometry::Anchor(_), _) => {
            let bounds = extent.and_then(|extent| text_visual_bounds(shape, extent));
            (bounds.map(corners).unwrap_or_default(), 0.0)
        }
    };
    let angle = rotation_of(shape);
    if angle.abs() > f32::EPSILON
        && let Some(pivot) = shape_pivot(shape, extent)
    {
        for point in &mut points {
            *point = rotate_point(*point, pivot, angle);
        }
    }
    let bounds = points_bounds(&points)?;
    Some(Rect {
        x: bounds.x - reach,
        y: bounds.y - reach,
        width: bounds.width + 2.0 * reach,
        height: bounds.height + 2.0 * reach,
    })
}

fn tremor(shape: &Shape) -> f32 {
    if shape.kind == "arrow" {
        shape.roughness().farthest_reach()
    } else {
        ink_drift(shape)
    }
}

fn reach_of_a_badge(shape: &Shape) -> f32 {
    let radius = shape.number("size");
    if shape.choice("style") == "outlined" {
        radius + (radius * RING_SHARE).max(THINNEST_RING)
    } else {
        radius
    }
}

fn corners(rect: Rect) -> Vec<Point> {
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    [
        (rect.x, rect.y),
        (right, rect.y),
        (right, bottom),
        (rect.x, bottom),
    ]
    .map(|(x, y)| Point { x, y })
    .to_vec()
}

fn ellipse(rect: Rect) -> Vec<Point> {
    let (half_width, half_height) = (rect.width / 2.0, rect.height / 2.0);
    (0..ELLIPSE_CORNERS)
        .map(|index| {
            let angle = f32::from(index) / f32::from(ELLIPSE_CORNERS) * std::f32::consts::TAU;
            Point {
                x: rect.x + half_width + half_width * angle.cos(),
                y: rect.y + half_height + half_height * angle.sin(),
            }
        })
        .collect()
}

fn segment(shape: &Shape, from: Point, to: Point) -> Vec<Point> {
    let control = arrow_curve_control(shape);
    let mut points = control.map_or_else(
        || vec![from, to],
        |control| curve_polyline(from, control, to),
    );
    let head = shape.choice("head");
    let mut add_head = |towards: Point, tip: Point| {
        let size = head_size_factor(shape.choice("head_size"));
        let head = arrow_head(towards, tip, shape.number("width"), size);
        points.extend([head.tip, head.left, head.right]);
    };
    if shape.kind == "arrow" && head != "none" {
        add_head(control.unwrap_or(from), to);
        if head == "double" {
            add_head(control.unwrap_or(to), from);
        }
    }
    points
}

impl Shape {
    fn place(&self) -> Option<Crop> {
        serde_json::from_value(self.options.get(PLACED_IN)?.clone()).ok()
    }

    pub(super) fn placed_in(&self, crop: Crop) -> Self {
        self.with_option(PLACED_IN, serde_json::to_value(crop).unwrap_or(Value::Null))
    }

    pub(super) fn placed_under(&self, crop: Option<Crop>) -> Self {
        match (self.place(), crop) {
            (None, _) => self.clone(),
            (Some(_), None) => self.placed_nowhere(),
            (Some(place), Some(crop)) => self.placed_in(around_both(place, crop)),
        }
    }

    pub(super) fn placed_nowhere(&self) -> Self {
        let mut shape = self.clone();
        shape.options.forget(PLACED_IN);
        shape
    }
}
