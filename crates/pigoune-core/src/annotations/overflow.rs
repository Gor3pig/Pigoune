use serde_json::Value;

use super::bubble::{bubble_parts, bubble_words_box, distance_to_segment, inside};
use super::geometry::{
    arrow_curve_control, arrow_head, curve_polyline, head_size_factor, ink_drift, normalized,
    rotate_point, rotation_of, shape_bounds, shape_pivot, text_visual_bounds,
};
use super::tools::Outline;
use super::{AnnotationDocument, AnnotationObject, Crop, Geometry, Point, Rect, Shape};

const PLACED_IN: &str = "placed_in";
const SQUARE_CORNER: f32 = 0.75;
const RING_SHARE: f32 = 0.08;
const THINNEST_RING: f32 = 0.75;
const ELLIPSE_CORNERS: u16 = 48;

pub struct Overflow<'a> {
    pub document: &'a AnnotationDocument,
    pub picture: Option<(u32, u32)>,
    pub measure: &'a dyn Fn(&Shape) -> (f32, f32),
    pub being_drawn: Option<&'a Shape>,
}

impl Overflow<'_> {
    #[must_use]
    pub fn allows(&self, index: usize) -> bool {
        let Some(shape) = self.document.objects.get(index).and_then(|o| o.shape()) else {
            return false;
        };
        self.document.shown_dressing().is_some()
            && !shape.belongs_to_the_image()
            && !self.is_cut_by_the_crop(shape)
            && !self.is_masked(index, shape)
    }

    #[must_use]
    pub fn is_cut_by_the_crop(&self, shape: &Shape) -> bool {
        let Some(crop) = self.document.crop else {
            return false;
        };
        let Some(ink) = Trace::of(shape, self.measure).bounds() else {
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

    fn is_masked(&self, index: usize, shape: &Shape) -> bool {
        let mut masks = self.document.objects[index + 1..]
            .iter()
            .filter(|object| object.is_rendered())
            .filter_map(AnnotationObject::shape)
            .chain(self.being_drawn)
            .filter(|above| above.hides_content())
            .filter_map(corners_of_a_box)
            .peekable();
        if masks.peek().is_none() {
            return false;
        }
        let trace = Trace::of(shape, self.measure);
        masks.any(|mask| trace.touches(&mask))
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

fn pixels(length: u32) -> f32 {
    f32::from(u16::try_from(length).unwrap_or(u16::MAX))
}

struct Part {
    points: Vec<Point>,
    is_solid: bool,
}

struct Trace {
    parts: Vec<Part>,
    reach: f32,
}

impl Trace {
    fn of(shape: &Shape, measure: &dyn Fn(&Shape) -> (f32, f32)) -> Self {
        let outline = shape.definition().map(|definition| definition.outline);
        let has_words = matches!(outline, Some(Outline::TextBox | Outline::Bubble));
        let extent = has_words.then(|| measure(shape));
        let line = shape.number("width") * SQUARE_CORNER + tremor(shape);
        let (mut parts, reach) = match (&shape.geometry, outline) {
            (Geometry::Box(bounds), Some(Outline::Ellipse)) => (
                vec![ellipse(normalized(*bounds), shape.toggle("fill"))],
                line,
            ),
            (Geometry::Box(bounds), Some(Outline::Rectangle)) => {
                (vec![frame(normalized(*bounds), shape.toggle("fill"))], line)
            }
            (Geometry::Box(_), Some(Outline::Bubble)) => {
                let solid = |points| Part {
                    points,
                    is_solid: true,
                };
                let parts = bubble_parts(shape).unwrap_or_default();
                let words = extent.and_then(|extent| bubble_words_box(shape, extent));
                (
                    parts
                        .into_iter()
                        .map(solid)
                        .chain(words.map(|words| frame(words, true)))
                        .collect(),
                    line,
                )
            }
            (Geometry::Box(bounds), _) => (vec![frame(normalized(*bounds), true)], 0.0),
            (Geometry::TwoPoints { from, to }, _) => (segment(shape, *from, *to), line),
            (Geometry::Polyline(points), _) => (vec![stroke(points.clone())], line),
            (Geometry::Anchor(at), Some(Outline::Disc)) => {
                (vec![stroke(vec![*at])], reach_of_a_badge(shape))
            }
            (Geometry::Anchor(_), _) => {
                let bounds = extent.and_then(|extent| text_visual_bounds(shape, extent));
                (
                    bounds
                        .map(|bounds| frame(bounds, true))
                        .into_iter()
                        .collect(),
                    0.0,
                )
            }
        };
        let angle = rotation_of(shape);
        if angle.abs() > f32::EPSILON
            && let Some(pivot) = shape_pivot(shape, extent)
        {
            for point in parts.iter_mut().flat_map(|part| &mut part.points) {
                *point = rotate_point(*point, pivot, angle);
            }
        }
        Self { parts, reach }
    }

    fn bounds(&self) -> Option<Rect> {
        let points = || self.parts.iter().flat_map(|part| &part.points);
        points().next()?;
        let left = points().map(|point| point.x).fold(f32::INFINITY, f32::min);
        let top = points().map(|point| point.y).fold(f32::INFINITY, f32::min);
        let right = points()
            .map(|point| point.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let bottom = points()
            .map(|point| point.y)
            .fold(f32::NEG_INFINITY, f32::max);
        Some(Rect {
            x: left - self.reach,
            y: top - self.reach,
            width: right - left + 2.0 * self.reach,
            height: bottom - top + 2.0 * self.reach,
        })
    }

    fn touches(&self, mask: &[Point]) -> bool {
        self.parts.iter().any(|part| {
            let is_around =
                part.is_solid && mask.iter().any(|corner| inside(&part.points, *corner));
            is_around || part.sides().any(|side| self.side_touches(side, mask))
        })
    }

    fn side_touches(&self, (from, to): (Point, Point), mask: &[Point]) -> bool {
        inside(mask, from)
            || inside(mask, to)
            || around(mask).any(|(start, end)| {
                cross_each_other((from, to), (start, end))
                    || [
                        distance_to_segment(from, start, end),
                        distance_to_segment(to, start, end),
                        distance_to_segment(start, from, to),
                        distance_to_segment(end, from, to),
                    ]
                    .iter()
                    .any(|distance| *distance <= self.reach)
            })
    }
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

impl Part {
    fn sides(&self) -> impl Iterator<Item = (Point, Point)> {
        let alone = (self.points.len() == 1).then(|| (self.points[0], self.points[0]));
        self.points
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .chain(alone)
    }
}

fn around(corners: &[Point]) -> impl Iterator<Item = (Point, Point)> {
    corners
        .iter()
        .enumerate()
        .map(|(index, corner)| (*corner, corners[(index + 1) % corners.len()]))
}

fn cross_each_other(first: (Point, Point), second: (Point, Point)) -> bool {
    let side = |line: (Point, Point), point: Point| {
        (line.1.x - line.0.x) * (point.y - line.0.y) - (line.1.y - line.0.y) * (point.x - line.0.x)
    };
    side(first, second.0) * side(first, second.1) < 0.0
        && side(second, first.0) * side(second, first.1) < 0.0
}

fn closed(mut points: Vec<Point>, is_solid: bool) -> Part {
    points.extend(points.first().copied());
    Part { points, is_solid }
}

fn stroke(points: Vec<Point>) -> Part {
    Part {
        points,
        is_solid: false,
    }
}

fn frame(rect: Rect, is_solid: bool) -> Part {
    closed(corners(rect), is_solid)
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

fn ellipse(rect: Rect, is_solid: bool) -> Part {
    let (half_width, half_height) = (rect.width / 2.0, rect.height / 2.0);
    let points = (0..ELLIPSE_CORNERS)
        .map(|index| {
            let angle = f32::from(index) / f32::from(ELLIPSE_CORNERS) * std::f32::consts::TAU;
            Point {
                x: rect.x + half_width + half_width * angle.cos(),
                y: rect.y + half_height + half_height * angle.sin(),
            }
        })
        .collect();
    closed(points, is_solid)
}

fn segment(shape: &Shape, from: Point, to: Point) -> Vec<Part> {
    let control = arrow_curve_control(shape);
    let shaft = control.map_or_else(
        || vec![from, to],
        |control| curve_polyline(from, control, to),
    );
    let mut parts = vec![stroke(shaft)];
    let head = shape.choice("head");
    let mut add_head = |towards: Point, tip: Point| {
        let size = head_size_factor(shape.choice("head_size"));
        let head = arrow_head(towards, tip, shape.number("width"), size);
        parts.push(closed(vec![head.tip, head.left, head.right], true));
    };
    if shape.kind == "arrow" && head != "none" {
        add_head(control.unwrap_or(from), to);
        if head == "double" {
            add_head(control.unwrap_or(to), from);
        }
    }
    parts
}

fn corners_of_a_box(shape: &Shape) -> Option<Vec<Point>> {
    let rect = shape_bounds(shape)?;
    let pivot = shape_pivot(shape, None)?;
    let angle = rotation_of(shape);
    let turned = corners(rect)
        .into_iter()
        .map(|corner| rotate_point(corner, pivot, angle));
    Some(turned.collect())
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
