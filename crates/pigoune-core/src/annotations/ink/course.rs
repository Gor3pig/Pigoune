use super::super::Point;

pub(super) const SHORTEST: f32 = 0.001;
const CORNER_ANGLE: f32 = 0.6;
const MOST_SECTIONS_OF_A_PLAIN_SHAPE: usize = 7;

pub(super) fn length_between(from: Point, to: Point) -> f32 {
    (to.x - from.x).hypot(to.y - from.y)
}

pub(super) fn length_of(points: &[Point]) -> f32 {
    points
        .windows(2)
        .map(|pair| length_between(pair[0], pair[1]))
        .sum()
}

pub(super) fn lerp(from: Point, to: Point, share: f32) -> Point {
    Point {
        x: from.x + (to.x - from.x) * share,
        y: from.y + (to.y - from.y) * share,
    }
}

pub(super) fn smooth_handles(
    before: Point,
    from: Point,
    to: Point,
    after: Point,
) -> (Point, Point) {
    let reach = length_between(from, to) / 3.0;
    let start = heading(before, from, to);
    let end = heading(from, to, after);
    (
        Point {
            x: from.x + start.0 * reach,
            y: from.y + start.1 * reach,
        },
        Point {
            x: to.x - end.0 * reach,
            y: to.y - end.1 * reach,
        },
    )
}

fn heading(before: Point, at: Point, after: Point) -> (f32, f32) {
    let (arriving, leaving) = (length_between(before, at), length_between(at, after));
    let slope = |from: Point, to: Point, length: f32| {
        let length = length.max(SHORTEST);
        ((to.x - from.x) / length, (to.y - from.y) / length)
    };
    let (first, second) = (slope(before, at, arriving), slope(at, after, leaving));
    let whole = (arriving + leaving).max(SHORTEST);
    (
        (first.0 * leaving + second.0 * arriving) / whole,
        (first.1 * leaving + second.1 * arriving) / whole,
    )
}

fn turn(before: Point, at: Point, after: Point) -> f32 {
    let (ax, ay) = (at.x - before.x, at.y - before.y);
    let (bx, by) = (after.x - at.x, after.y - at.y);
    (ax * by - ay * bx).atan2(ax * bx + ay * by).abs()
}

fn without_repeats(points: &[Point], closed: bool) -> Vec<Point> {
    let mut clean: Vec<Point> = Vec::with_capacity(points.len() + 1);
    for point in points {
        if clean
            .last()
            .is_none_or(|last| length_between(*last, *point) > SHORTEST)
        {
            clean.push(*point);
        }
    }
    if closed && clean.len() > 1 && length_between(clean[0], clean[clean.len() - 1]) <= SHORTEST {
        clean.pop();
    }
    clean
}

fn corners_of_a_loop(points: &[Point]) -> Vec<usize> {
    let count = points.len();
    (0..count)
        .filter(|index| {
            let before = points[(index + count - 1) % count];
            let after = points[(index + 1) % count];
            turn(before, points[*index], after) > CORNER_ANGLE
        })
        .collect()
}

pub(super) fn starting_far_from_a_corner(points: &[Point]) -> Vec<Point> {
    let mut points = without_repeats(points, true);
    let corners = corners_of_a_loop(&points);
    if corners.is_empty() || corners.len() > MOST_SECTIONS_OF_A_PLAIN_SHAPE {
        return points;
    }
    points.rotate_left(corners[0]);
    let mut longest = (0.0, 0);
    let ends = corners
        .iter()
        .skip(1)
        .map(|corner| corner - corners[0])
        .chain([points.len()]);
    let mut start = 0;
    for end in ends {
        let length = length_of(&points[start..end]);
        if length > longest.0 {
            longest = (length, middle_of(&points, start, end, length));
        }
        start = end;
    }
    points.rotate_left(longest.1);
    points
}

fn middle_of(points: &[Point], start: usize, end: usize, length: f32) -> usize {
    let mut along = 0.0;
    (start + 1..end)
        .find(|index| {
            along += length_between(points[index - 1], points[*index]);
            along >= length / 2.0
        })
        .unwrap_or(start)
}

pub(super) struct Course {
    pub sections: Vec<Vec<Point>>,
    pub closed: bool,
}

impl Course {
    pub fn through(points: &[Point], closed: bool) -> Self {
        let mut clean = without_repeats(points, closed);
        let mut sections = Vec::new();
        if clean.len() > 1 {
            if closed {
                clean.push(clean[0]);
            }
            let mut current = vec![clean[0]];
            for index in 1..clean.len() {
                current.push(clean[index]);
                let ends = index + 1 == clean.len()
                    || turn(clean[index - 1], clean[index], clean[index + 1]) > CORNER_ANGLE;
                if ends {
                    sections.push(std::mem::replace(&mut current, vec![clean[index]]));
                }
            }
        }
        Self { sections, closed }
    }

    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    pub fn is_smooth_loop(&self) -> bool {
        self.closed && self.sections.len() == 1
    }

    pub fn closes_without_a_corner(&self) -> bool {
        let ends = self.sections.first().zip(self.sections.last());
        self.closed
            && ends.is_some_and(|(first, last)| {
                turn(last[last.len() - 2], first[0], first[1]) <= CORNER_ANGLE
            })
    }

    pub fn is_scalloped(&self) -> bool {
        self.closed && self.sections.len() > MOST_SECTIONS_OF_A_PLAIN_SHAPE
    }

    pub fn shortest_section(&self) -> f32 {
        self.sections
            .iter()
            .map(|section| length_of(section))
            .fold(f32::INFINITY, f32::min)
    }

    pub fn length(&self) -> f32 {
        self.sections.iter().map(|section| length_of(section)).sum()
    }
}
