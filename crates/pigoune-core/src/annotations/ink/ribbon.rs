use super::super::Point;
use super::super::sketch::{PathStep, Stroke};
use super::course::{SHORTEST, lerp, smooth_handles};

const QUARTER_ARC_HANDLE: f32 = 0.552_284_8;

#[derive(Debug, Clone, Copy)]
pub(super) struct Spot {
    pub at: Point,
    pub half: f32,
}

pub(super) fn disc(center: Point, radius: f32) -> Stroke {
    let handle = radius * QUARTER_ARC_HANDLE;
    let at = |x: f32, y: f32| Point {
        x: center.x + x,
        y: center.y + y,
    };
    vec![
        PathStep::MoveTo(at(radius, 0.0)),
        PathStep::CubicTo(at(radius, -handle), at(handle, -radius), at(0.0, -radius)),
        PathStep::CubicTo(at(-handle, -radius), at(-radius, -handle), at(-radius, 0.0)),
        PathStep::CubicTo(at(-radius, handle), at(-handle, radius), at(0.0, radius)),
        PathStep::CubicTo(at(handle, radius), at(radius, handle), at(radius, 0.0)),
    ]
}

pub(super) fn ribbon(spots: &[Spot]) -> Vec<Stroke> {
    let last = spots.len() - 1;
    let mut left: Vec<Point> = Vec::with_capacity(spots.len());
    let mut right: Vec<Point> = Vec::with_capacity(spots.len());
    for (index, spot) in spots.iter().enumerate() {
        let ahead = spots[(index + 1).min(last)].at;
        let behind = spots[index.saturating_sub(1)].at;
        let (dx, dy) = (ahead.x - behind.x, ahead.y - behind.y);
        let length = dx.hypot(dy).max(SHORTEST);
        let along = (dx / length, dy / length);
        keep_if_it_advances(&mut left, beside(*spot, along, 1.0), along);
        keep_if_it_advances(&mut right, beside(*spot, along, -1.0), along);
    }
    right.reverse();
    let mut body = vec![PathStep::MoveTo(left[0])];
    follow(&left, &mut body);
    let (from, to) = (left[left.len() - 1], right[0]);
    body.push(PathStep::CubicTo(
        lerp(from, to, 1.0 / 3.0),
        lerp(from, to, 2.0 / 3.0),
        to,
    ));
    follow(&right, &mut body);
    vec![
        body,
        disc(spots[0].at, spots[0].half),
        disc(spots[last].at, spots[last].half),
    ]
}

fn beside(spot: Spot, along: (f32, f32), side: f32) -> Point {
    Point {
        x: spot.at.x - along.1 * spot.half * side,
        y: spot.at.y + along.0 * spot.half * side,
    }
}

fn keep_if_it_advances(edge: &mut Vec<Point>, next: Point, along: (f32, f32)) {
    let advances = edge.last().is_none_or(|previous| {
        (next.x - previous.x) * along.0 + (next.y - previous.y) * along.1 > 0.0
    });
    if advances {
        edge.push(next);
    }
}

fn follow(edge: &[Point], steps: &mut Stroke) {
    let last = edge.len() - 1;
    for index in 0..last {
        let before = edge[index.saturating_sub(1)];
        let (from, to) = (edge[index], edge[index + 1]);
        let after = edge[(index + 2).min(last)];
        let (first, second) = smooth_handles(before, from, to, after);
        steps.push(PathStep::CubicTo(first, second, to));
    }
}
